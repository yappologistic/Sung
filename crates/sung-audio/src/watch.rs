//! Noticing that outputs come and go.
//!
//! cpal lists devices and does not say when the list has changed, so this keeps a connection to
//! `PipeWire` of its own that hears about every new and removed object, about the output the
//! system chose, and about where each card's sound leaves it. It sleeps in between.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::CStr;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use pipewire::channel::{Sender, channel};
use pipewire::context::ContextRc;
use pipewire::core::PW_ID_CORE;
use pipewire::device::{Device, DeviceListener};
use pipewire::keys::{DEVICE_ID, MEDIA_CLASS, NODE_NAME};
use pipewire::loop_::Timeout;
use pipewire::main_loop::MainLoopRc;
use pipewire::metadata::{Metadata, MetadataListener};
use pipewire::registry::RegistryRc;
use pipewire::spa::param::ParamType;
use pipewire::spa::pod::Pod;
use pipewire::spa::sys;
use pipewire::spa::utils::Id;
use pipewire::spa::utils::dict::DictRef;
use pipewire::types::ObjectType;

use crate::plugs::{Ends, Plugs, Pulled};

/// The kinds of nodes that sound can go to.
const OUTPUTS: [&str; 2] = ["Audio/Sink", "Audio/Duplex"];
/// The pause before looking for a sound server that went away, and how often to look.
const PAUSE: Duration = Duration::from_secs(2);
const LOOKS: u32 = 30;

/// What happened to the outputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// One came or went.
    Outputs,
    /// One cannot be heard any more where it was: it went, or headphones were pulled out of it.
    Pulled {
        /// Its [`Device::id`](crate::Device::id).
        id: Arc<str>,
        /// Whether it was the system's choice.
        system: bool,
    },
    /// Sound goes somewhere else.
    Route(Route),
}

/// Where sound goes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Route {
    /// The [`Device::id`](crate::Device::id) of the output the system chose.
    pub system: Option<Arc<str>>,
    /// Those of the outputs that are heard in headphones now, as far as they say so.
    pub ears: Vec<Arc<str>>,
}

/// Watches until it is dropped.
pub struct Watch {
    stop: Option<Box<dyn FnOnce() + Send>>,
}

impl fmt::Debug for Watch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Watch").finish_non_exhaustive()
    }
}

impl Watch {
    /// A watch that `stop` ends. It runs when this is dropped.
    pub fn new(stop: impl FnOnce() + Send + 'static) -> Self {
        Self {
            stop: Some(Box::new(stop)),
        }
    }

    /// Calls `changed` on a thread of its own when something happened to an output. Several calls
    /// may follow each other closely. `None` when the thread cannot be started; without `PipeWire`
    /// it ends at once.
    pub(crate) fn pipewire(changed: impl Fn(Change) + Send + 'static) -> Option<Self> {
        let (stop, stopped) = channel::<()>();
        let thread = std::thread::Builder::new()
            .name("devices".into())
            .spawn(move || {
                let _ = watch(stopped, changed);
            })
            .ok()?;
        Some(Self::new(move || {
            end(&stop);
            let _ = thread.join();
        }))
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop();
        }
    }
}

fn end(stop: &Sender<()>) {
    // Fails when it has ended already.
    let _ = stop.send(());
}

fn watch(
    stopped: pipewire::channel::Receiver<()>,
    changed: impl Fn(Change) + 'static,
) -> Result<(), pipewire::Error> {
    // cpal starts and stops the library as it needs it. This keeps it started, which is counted.
    pipewire::init();
    let changed = Rc::new(changed);
    let main_loop = MainLoopRc::new(None)?;
    let over = Rc::new(Cell::new(false));
    let _stopped = stopped.attach(main_loop.loop_(), {
        let (main_loop, over) = (main_loop.downgrade(), Rc::clone(&over));
        move |()| {
            over.set(true);
            if let Some(main_loop) = main_loop.upgrade() {
                main_loop.quit();
            }
        }
    });
    let context = ContextRc::new(&main_loop, None)?;
    // Without a server at the start this computer does without `PipeWire`.
    follow(&main_loop, &context, &changed)?;
    let mut looks = 0;
    while !over.get() && looks < LOOKS {
        main_loop.loop_().iterate(Timeout::Finite(PAUSE));
        looks += 1;
        if !over.get() && follow(&main_loop, &context, &changed).is_ok() {
            looks = 0;
        }
    }
    Ok(())
}

/// What one connection knows.
struct Follower<F> {
    changed: Rc<F>,
    plugs: Rc<RefCell<Plugs>>,
    /// What was last told.
    ends: Rc<RefCell<Ends>>,
    /// The cards and the system's choice, each behind its listener, which has to go first. They
    /// are kept because they fall silent when dropped, and each goes with its object.
    heard: RefCell<HashMap<u32, Box<dyn Any>>>,
}

impl<F: Fn(Change) + 'static> Follower<F> {
    fn came(&self, registry: &RegistryRc, object: &pipewire::registry::GlobalObject<&DictRef>) {
        let prop = |key: &str| object.props.and_then(|props| props.get(key));
        let class = prop(*MEDIA_CLASS);
        match object.type_ {
            ObjectType::Node if class.is_some_and(|class| OUTPUTS.contains(&class)) => {
                let name = prop(*NODE_NAME).unwrap_or_default();
                let card = prop(*DEVICE_ID).and_then(|id| id.parse().ok());
                let part = prop("card.profile.device").and_then(|part| part.parse().ok());
                let mut plugs = self.plugs.borrow_mut();
                plugs.sink_came(object.id, name, card, part);
                (self.changed)(Change::Outputs);
                tell_ends(&*self.changed, &plugs, &self.ends);
            }
            ObjectType::Device if class == Some("Audio/Device") => {
                if let Ok(card) = registry.bind::<Device, _>(object) {
                    let listener = self.listen_to_card(object.id, &card);
                    card.subscribe_params(&[ParamType::Route]);
                    let heard = Box::new((listener, card));
                    self.heard.borrow_mut().insert(object.id, heard);
                }
            }
            ObjectType::Metadata if prop("metadata.name") == Some("default") => {
                if let Ok(choice) = registry.bind::<Metadata, _>(object) {
                    let heard = Box::new((self.listen_to_choice(&choice), choice));
                    self.heard.borrow_mut().insert(object.id, heard);
                }
            }
            _ => {}
        }
    }

    fn listen_to_card(&self, id: u32, card: &Device) -> DeviceListener {
        let (plugs, changed) = (Rc::clone(&self.plugs), Rc::clone(&self.changed));
        let ends = Rc::clone(&self.ends);
        card.add_listener_local()
            .param(move |_, kind, _, _, pod| {
                let route = pod.filter(|_| kind == ParamType::Route).and_then(route);
                if let Some((part, name)) = route {
                    let pulled = plugs.borrow_mut().routed(id, part, &name);
                    for pulled in pulled {
                        tell(&*changed, pulled);
                    }
                    tell_ends(&*changed, &plugs.borrow(), &ends);
                }
            })
            .register()
    }

    fn listen_to_choice(&self, choice: &Metadata) -> MetadataListener {
        let (plugs, changed) = (Rc::clone(&self.plugs), Rc::clone(&self.changed));
        let ends = Rc::clone(&self.ends);
        choice
            .add_listener_local()
            .property(move |_, key, _, value| {
                // Without a key everything was taken back.
                if key.is_none_or(|key| key == "default.audio.sink") {
                    plugs.borrow_mut().system_uses(value.and_then(named));
                    tell_ends(&*changed, &plugs.borrow(), &ends);
                }
                0
            })
            .register()
    }

    fn went(&self, id: u32) {
        self.heard.borrow_mut().remove(&id);
        let pulled = self.plugs.borrow_mut().gone(id);
        if let Some(pulled) = pulled {
            tell(&*self.changed, pulled);
            (self.changed)(Change::Outputs);
        }
        tell_ends(&*self.changed, &self.plugs.borrow(), &self.ends);
    }
}

fn tell(changed: &impl Fn(Change), Pulled { sink, system }: Pulled) {
    let id = id_of(&sink);
    changed(Change::Pulled { id, system });
}

/// Says where sound goes, if that is another place than before.
fn tell_ends(changed: &impl Fn(Change), plugs: &Plugs, before: &RefCell<Ends>) {
    let now = plugs.ends();
    if *before.borrow() != now {
        changed(Change::Route(Route {
            system: now.system.as_deref().map(id_of),
            ears: now.ears.iter().map(|sink| id_of(sink)).collect(),
        }));
        *before.borrow_mut() = now;
    }
}

/// The name cpal has for a sink.
fn id_of(sink: &str) -> Arc<str> {
    let id = cpal::DeviceId::new(cpal::HostId::PipeWire, sink);
    id.to_string().into()
}

/// The part of the card and the name out of a route, if it is one for sound that goes out.
fn route(pod: &Pod) -> Option<(i32, String)> {
    let route = pod.as_object().ok()?;
    let value = |key: u32| {
        route
            .find_prop(Id(key))
            .map(pipewire::spa::pod::PodProp::value)
    };
    let direction = value(sys::SPA_PARAM_ROUTE_direction)?.get_id().ok()?;
    if direction.0 != sys::SPA_DIRECTION_OUTPUT {
        return None;
    }
    let part = value(sys::SPA_PARAM_ROUTE_device)?.get_int().ok()?;
    let name: &CStr = value(sys::SPA_PARAM_ROUTE_name)?.get_string_raw().ok()??;
    Some((part, name.to_string_lossy().into_owned()))
}

/// The name in `{ "name": "…" }`, which is how the choice is written. Names of sinks have no
/// characters that JSON would write in another way.
fn named(value: &str) -> Option<String> {
    let (_, after) = value.split_once("\"name\"")?;
    let name = after.split('"').nth(1)?;
    Some(name.to_owned())
}

/// Listens until the loop is told to quit or the server goes away.
fn follow(
    main_loop: &MainLoopRc,
    context: &ContextRc,
    changed: &Rc<impl Fn(Change) + 'static>,
) -> Result<(), pipewire::Error> {
    let core = context.connect_rc(None)?;
    let _errors = core
        .add_listener_local()
        .error({
            let main_loop = main_loop.downgrade();
            move |id, _, _, _| {
                // An error of the connection itself, which is over.
                if id == PW_ID_CORE
                    && let Some(main_loop) = main_loop.upgrade()
                {
                    main_loop.quit();
                }
            }
        })
        .register();
    let registry = core.get_registry_rc()?;
    let follower = Rc::new(Follower {
        changed: Rc::clone(changed),
        plugs: Rc::default(),
        ends: Rc::default(),
        heard: RefCell::default(),
    });
    let _objects = registry
        .add_listener_local()
        .global({
            // Not the registry itself, which holds this listener.
            let (follower, registry) = (Rc::clone(&follower), registry.downgrade());
            move |object| {
                if let Some(registry) = registry.upgrade() {
                    follower.came(&registry, object);
                }
            }
        })
        .global_remove(move |id| follower.went(id))
        .register();
    main_loop.run();
    // They went with the server, or this is the end and nobody listens.
    changed(Change::Outputs);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choice_is_read_as_it_is_written() {
        let name = Some("alsa_output.pci-0000_00_1f.3.analog-stereo".to_owned());
        for text in [
            r#"{ "name": "alsa_output.pci-0000_00_1f.3.analog-stereo" }"#,
            r#"{"name":"alsa_output.pci-0000_00_1f.3.analog-stereo"}"#,
        ] {
            assert_eq!(named(text), name);
        }
        for text in ["", "{}", r#"{"name"#, r#"{"name""#, r#"{"name":"#, "name"] {
            assert_eq!(named(text), None);
        }
    }
}
