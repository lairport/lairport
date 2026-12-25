// Swipes in from the left or right edge of the simulator's screen, with the mouse in Simulator's
// window. A swipe from AXe carries no screen-edge flag, so no screen-edge gesture starts from it
// (cameroncooke/AXe#111). Simulator flags a drag that comes in from the bezel, as a person's would.
// Run it with Simulator in front, showing the one simulator.
//
//   swift tests/visual/edge-swipe.swift left
import AppKit
import ApplicationServices

func fail(_ message: String) -> Never {
    FileHandle.standardError.write("\(message)\n".data(using: .utf8)!)
    exit(1)
}

let side = CommandLine.arguments.dropFirst().first ?? ""
guard side == "left" || side == "right" else { fail("Usage: swift tests/visual/edge-swipe.swift left|right") }
guard AXIsProcessTrusted() else { fail("This process may not use the mouse. Allow it in System Settings › Privacy & Security › Accessibility.") }
guard let simulator = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.iphonesimulator").first else {
    fail("Simulator isn't open.")
}

func value<T>(_ element: AXUIElement, _ attribute: String) -> T? {
    var answer: CFTypeRef?
    guard AXUIElementCopyAttributeValue(element, attribute as CFString, &answer) == .success else { return nil }
    return answer as? T
}

// The simulator's screen is the one group in Simulator's window.
let app = AXUIElementCreateApplication(simulator.processIdentifier)
func screenFrame() -> CGRect? {
    let windows: [AXUIElement] = value(app, kAXWindowsAttribute) ?? []
    let screen = windows.lazy.compactMap { window -> AXUIElement? in
        let children: [AXUIElement] = value(window, kAXChildrenAttribute) ?? []
        return children.first { (value($0, kAXRoleAttribute) as String?) == kAXGroupRole }
    }.first
    guard let screen, let position: AXValue = value(screen, kAXPositionAttribute), let size: AXValue = value(screen, kAXSizeAttribute) else {
        return nil
    }
    var origin = CGPoint.zero, extent = CGSize.zero
    AXValueGetValue(position, .cgPoint, &origin)
    AXValueGetValue(size, .cgSize, &extent)
    return CGRect(origin: origin, size: extent)
}

// The first swipe of a run opens Simulator's window, and a drag sent while the window still comes
// in misses the screen. So wait, up to 15 seconds, until Simulator is in front and its screen has
// held still for half a second.
var frame: CGRect?
for _ in 1...30 {
    simulator.activate()
    // The run loop, rather than a sleep, so that isActive follows.
    RunLoop.current.run(until: Date().addingTimeInterval(0.5))
    let now = screenFrame()
    if simulator.isActive, let now, now.width > 0, now == frame { break }
    frame = now
}
guard let frame else { fail("Simulator's window shows no simulator.") }
let origin = frame.origin, extent = frame.size

// Ten points out on the bezel. A drag from two to four points out reaches no app, and one from in
// the screen has no edge.
let y = origin.y + extent.height / 2
let (from, to) = side == "left"
    ? (origin.x - 10, origin.x + extent.width * 0.8)
    : (origin.x + extent.width + 10, origin.x + extent.width * 0.2)

let source = CGEventSource(stateID: .hidSystemState)
func post(_ type: CGEventType, _ x: CGFloat) {
    CGEvent(mouseEventSource: source, mouseType: type, mouseCursorPosition: CGPoint(x: x, y: y), mouseButton: .left)?.post(tap: .cghidEventTap)
}
post(.mouseMoved, from)
usleep(100_000)
post(.leftMouseDown, from)
// 0.4 seconds, in 30 moves.
for step in 1...30 {
    usleep(13_000)
    post(.leftMouseDragged, from + (to - from) * CGFloat(step) / 30)
}
post(.leftMouseUp, to)
