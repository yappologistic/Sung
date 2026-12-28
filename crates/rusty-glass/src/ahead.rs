//! The shaders of the glass as Windows takes them, compiled ahead.
//!
//! Windows has its compiler of shaders run on the processor and keeps nothing of what it made. For
//! the glass that takes 18 s, at every start. Rune brings its own shaders compiled for the same
//! reason. It finds these by a hash of their text, so one that is not here, because it was changed,
//! is still compiled when it is needed.

/// Has them found from now on. Other systems compile what they need in milliseconds.
pub(crate) fn register() {
    #[cfg(windows)]
    rune::gpu::register_builtin_dxbc_library(include_bytes!("ahead/glass.dxbc"), &table::ENTRIES);
}

#[cfg(any(windows, test))]
#[path = "ahead/table.rs"]
mod table;

#[cfg(test)]
mod tests {
    use super::table::ENTRIES;
    use crate::render;

    #[test]
    fn what_was_compiled_ahead_is_what_the_shaders_say_now() {
        let mut wanted: Vec<_> = render::stages()
            .iter()
            .map(|(source, entry)| key(source, entry))
            .collect();
        wanted.sort();
        let there: Vec<_> = ENTRIES.iter().map(|entry| entry.key.to_owned()).collect();
        if there == wanted {
            return;
        }
        #[cfg(windows)]
        windows::compile();
        panic!(
            "The shaders of the glass have changed. On Windows this test has just compiled them \
             into target/ahead, and a run on GitHub keeps that. It has to replace src/ahead."
        );
    }

    /// The name of a stage in the table of Rune.
    fn key(source: &str, entry: &str) -> String {
        let hash = rune::gpu::builtin_dxbc::archive_blake3_hex(source.as_bytes());
        format!("{}:{entry}", &hash[..32])
    }

    #[cfg(windows)]
    mod windows {
        use std::cell::RefCell;
        use std::fmt::Write as _;
        use std::path::Path;

        use rune::gpu::dx12::shader::{
            Dx12WgslCompilerHooks, RootSignatureBindings, ShaderStageKind, compile_hlsl_fxc,
            register_wgsl_compiler,
        };
        use rune::gpu::wgsl_hooks::{self, HlslEmitRequest};

        thread_local! {
            /// What was compiled, each by its name.
            static MADE: RefCell<Vec<(String, Vec<u8>)>> = const { RefCell::new(Vec::new()) };
        }

        /// Compiles what the pipelines ask for as Rune does, and keeps it.
        fn keep(
            source: &str,
            entry: &str,
            stage: ShaderStageKind,
            bindings: &RootSignatureBindings,
            constants: &[(&str, f64)],
        ) -> Result<Vec<u8>, String> {
            let request = HlslEmitRequest {
                source,
                entry_point: Some(entry),
                resource_map: &bindings.resource_map,
                sampler_index_buffers: &bindings.sampler_index_buffers,
                immediates_register: bindings.immediates.map(|(space, at, _)| (space, at)),
                special_constants_register: bindings.special_constants,
                constants,
            };
            let hlsl = (wgsl_hooks::get().unwrap().emit_hlsl)(&request)?;
            let profile = match stage {
                ShaderStageKind::Vertex => "vs_5_1",
                ShaderStageKind::Fragment => "ps_5_1",
                ShaderStageKind::Compute => "cs_5_1",
            };
            let made = compile_hlsl_fxc(&hlsl.source, entry, profile).map_err(|e| e.to_string())?;
            MADE.with_borrow_mut(|all| all.push((super::key(source, entry), made.clone())));
            Ok(made)
        }

        /// Writes both files anew.
        pub(super) fn compile() {
            assert!(register_wgsl_compiler(Dx12WgslCompilerHooks {
                compile: keep
            }));
            let gpu = rune::render::Gpu::test_headless().unwrap();
            rune::gpu::builtin_dxbc::with_enabled(false, || crate::render::warm(&gpu.device));
            let mut all = MADE.take();
            all.sort();
            all.dedup();
            let mut library = Vec::new();
            let mut table = format!(
                "//! Written by the test in `ahead.rs`.\n\n\
                 use rune::gpu::BuiltinDxbcEntry;\n\n\
                 pub(super) static ENTRIES: [BuiltinDxbcEntry; {}] = [\n",
                all.len()
            );
            for (key, made) in all {
                write!(
                    table,
                    "    BuiltinDxbcEntry {{\n        key: \"{key}\",\n        \
                     byte_offset: {},\n        byte_len: {},\n    }},\n",
                    library.len(),
                    made.len()
                )
                .unwrap();
                library.extend(made);
            }
            table.push_str("];\n");
            let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ahead");
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("glass.dxbc"), library).unwrap();
            std::fs::write(folder.join("table.rs"), table).unwrap();
        }
    }
}
