# Approve a webhook after an upgrade

A local administrator opens a workflow created before migration 28. The destination, attachment choice, parameter names and header names are visible before approval. The summary keeps secret header values out of view.

| Window | Light | Dark |
| --- | --- | --- |
| 1440 × 970 | [Desktop](desktop-light.png) | [Desktop](desktop-dark.png) |
| 390 × 844 | [Phone size](phone-light.png) | [Phone size](phone-dark.png) |

These screenshots show Chromium 161.0.8219.4 and the production web build at `99f818eb4`. Both window sizes used the same browser. An isolated Linux server held an invented archive and a receiver on the loopback interface.

The first PDF matched the rule and sent nothing. The administrator opened the editor with Enter, approved with Space and saved with Enter. The second PDF produced one form with both parameters, the configured header and the original file. The received bytes matched the uploaded PDF. The browser reported no page errors or requests to other sites.
