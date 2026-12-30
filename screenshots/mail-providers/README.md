# Connecting a mailbox

These images show Depaper at `aa4e4da13` in Chromium 161.0.8219.4 on Linux.
The running server used an empty SQLite archive and test application settings.
The page is in English. The signed-in administrator may add accounts.

| Window | Light | Dark |
| --- | --- | --- |
| 1440 × 960 | [Desktop](desktop-light.png) | [Desktop](desktop-dark.png) |
| 390 × 844 | [Phone](phone-light.png) | [Phone](phone-dark.png) |

Both sizes fit without horizontal scrolling. Enter on **Connect Gmail** and
Space on **Connect Outlook** opened the respective sign-in addresses. The
test intercepted both requests before they reached a provider. It checked the
state, callback address and PKCE challenge. A refusal showed one message.
Reloading the page did not repeat it.

A real sign-in at each provider remains a release check.
