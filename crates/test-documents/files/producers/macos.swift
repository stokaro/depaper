import AppKit
let folder = CommandLine.arguments[1]
for name in ["LiberationSans-Regular", "LiberationSerif-Regular"] {
    let file = URL(fileURLWithPath: "\(folder)/\(name).ttf") as CFURL
    CTFontManagerRegisterFontsForURL(file, .process, nil)
}
let text = """
Marlowe Street Boiler Service

Your customer number is 40713 and the number of this report is 2025-0318.
Nothing is due now, because the amount is part of your service contract.
The next visit costs 84.50 € for “ninety minutes” – the café is closed.

"""
let view = NSTextView(frame: NSRect(x: 0, y: 0, width: 595, height: 842))
view.textContainerInset = NSSize(width: 60, height: 60)
let content = NSMutableAttributedString(string: text, attributes: [.font: NSFont(name: "LiberationSerif", size: 12)!])
content.addAttribute(.font, value: NSFont(name: "LiberationSans", size: 16)!, range: NSRange(location: 0, length: 29))
view.textStorage!.setAttributedString(content)
try! view.dataWithPDF(inside: view.bounds).write(to: URL(fileURLWithPath: "\(folder)/macos.pdf"))
