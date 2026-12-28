// A hand for a Mac: presses what has a name for screen readers, and types.
//
//   hand press NAME | hand key cmd+j | hand type WORDS | hand tree

import AppKit
import ApplicationServices

func fail(_ why: String) -> Never {
  FileHandle.standardError.write((why + "\n").data(using: .utf8)!)
  exit(1)
}

func read(_ of: AXUIElement, _ what: String) -> AnyObject? {
  var value: AnyObject?
  AXUIElementCopyAttributeValue(of, what as CFString, &value)
  return value
}

func names(_ of: AXUIElement) -> [String] {
  [kAXTitleAttribute, kAXDescriptionAttribute, kAXValueAttribute, kAXPlaceholderValueAttribute]
    .compactMap { read(of, $0 as String) as? String }.filter { !$0.isEmpty }
}

func walk(_ of: AXUIElement, _ depth: Int = 0, _ visit: (AXUIElement, Int) -> Bool) -> Bool {
  if visit(of, depth) { return true }
  let children = read(of, kAXChildrenAttribute as String) as? [AXUIElement] ?? []
  return children.contains { walk($0, depth + 1, visit) }
}

func post(_ code: CGKeyCode, _ flags: CGEventFlags, _ words: String? = nil) {
  for down in [true, false] {
    let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)!
    event.flags = flags
    if let words {
      let units = Array(words.utf16)
      event.keyboardSetUnicodeString(stringLength: units.count, unicodeString: units)
    }
    event.post(tap: .cghidEventTap)
    usleep(20_000)
  }
}

guard let app = NSWorkspace.shared.runningApplications.first(where: { $0.localizedName == "Sung" })
else { fail("Sung does not run") }
let top = AXUIElementCreateApplication(app.processIdentifier)
// Sung tells what is in its window once somebody asks for that, as VoiceOver does.
AXUIElementSetAttributeValue(top, "AXManualAccessibility" as CFString, kCFBooleanTrue)
let words = CommandLine.arguments.dropFirst()
let what = words.dropFirst().joined(separator: " ")
switch words.first {
case "tree":
  _ = walk(top) { it, depth in
    let role = read(it, kAXRoleAttribute as String) as? String ?? "?"
    print(String(repeating: " ", count: depth) + role, names(it).joined(separator: " | "))
    return false
  }
case "press":
  for _ in 0..<40 {
    let found = walk(top) { it, _ in
      // A row says more after its title.
      guard names(it).contains(where: { $0 == what || $0.hasPrefix(what + ", ") }) else { return false }
      var place = CGPoint.zero
      var size = CGSize.zero
      guard let at = read(it, kAXPositionAttribute as String),
        let large = read(it, kAXSizeAttribute as String)
      else { return false }
      AXValueGetValue(at as! AXValue, .cgPoint, &place)
      AXValueGetValue(large as! AXValue, .cgSize, &size)
      guard size.width > 0, size.height > 0 else { return false }
      let middle = CGPoint(x: place.x + size.width / 2, y: place.y + size.height / 2)
      for kind in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] {
        let event = CGEvent(
          mouseEventSource: nil, mouseType: kind, mouseCursorPosition: middle, mouseButton: .left)!
        // Otherwise those of the last keys still count.
        event.flags = []
        event.post(tap: .cghidEventTap)
        usleep(60_000)
      }
      return true
    }
    if found { exit(0) }
    usleep(250_000)
  }
  fail("nothing is called \(what)")
case "key":
  let codes: [String: CGKeyCode] = [
    "a": 0, "f": 3, "g": 5, "q": 12, "w": 13, "y": 16, "1": 18, "3": 20, "[": 33, "p": 35,
    "l": 37, "j": 38, ",": 43, "m": 46, "enter": 36, "tab": 48, "space": 49, "esc": 53,
    "left": 123, "right": 124, "down": 125, "up": 126,
  ]
  let held: [String: CGEventFlags] = [
    "cmd": .maskCommand, "shift": .maskShift, "option": .maskAlternate, "ctrl": .maskControl,
  ]
  var flags: CGEventFlags = []
  for part in what.split(separator: "+").map(String.init) {
    if let one = held[part] { flags.insert(one) }
    if let code = codes[part] { post(code, flags) }
  }
case "type":
  for letter in what { post(0, [], String(letter)) }
default:
  fail("press, key, type or tree")
}
