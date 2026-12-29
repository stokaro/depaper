# Review a workflow before enabling mail

A local administrator opens an enabled workflow after upgrading an archive. The recipients and the attachment setting are visible before the administrator approves the action.

| Window | Light | Dark |
| --- | --- | --- |
| 1440 × 970 | [Desktop](desktop-light.png) | [Desktop](desktop-dark.png) |
| 390 × 844 | [Phone size](phone-light.png) | [Phone size](phone-dark.png) |

These are Chromium 161.0.8219.4 screenshots of the production web build at `ff8e493a4`. The test used a real Depaper server in an isolated Linux environment, an invented archive and a loopback SMTP receiver. A local superuser created the rule before migration 27. The new server reported one action requiring review at startup.

The first matching PDF produced no SMTP recipients. The administrator opened the editor with Enter, approved with Space and saved with Enter. The next matching PDF reached both example addresses in a single message. The attachment matched the original bytes. The browser reported no page errors or requests to other sites. The narrow view uses the same browser with a smaller viewport.
