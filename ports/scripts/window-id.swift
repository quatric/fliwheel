// Print the window number of the largest on-screen window of a process (macOS).
import CoreGraphics

let pid = Int(CommandLine.arguments[1])!
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
var best = (area: 0.0, number: 0)
for window in list where window[kCGWindowOwnerPID as String] as? Int == pid {
    let bounds = window[kCGWindowBounds as String] as! [String: Double]
    let area = bounds["Width"]! * bounds["Height"]!
    if area > best.area { best = (area, window[kCGWindowNumber as String] as! Int) }
}
if best.number == 0 { exit(1) }
print(best.number)
