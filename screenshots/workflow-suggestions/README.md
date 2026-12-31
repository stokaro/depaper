# Automatic workflow suggestions

An administrator saves a workflow to fill in the title and tags of incoming letters. The list shows that automatic suggestions are paused. The editor explains which data the model can receive and which fields it may change.

| View | Window | Light | Dark |
| --- | --- | --- | --- |
| Workflows | 1440 × 950 | [Light](paused-light-1440.png) | [Dark](paused-dark-1440.png) |
| Workflows | 390 × 844 | [Light](paused-light-390.png) | [Dark](paused-dark-390.png) |
| Action | 1440 × 950 | [Light](editor-light-1440.png) | [Dark](editor-dark-1440.png) |
| Action | 390 × 844 | [Light](editor-light-390.png) | [Dark](editor-dark-390.png) |

Chromium 161.0.8219.4 displayed the production web build from source tree `f0dbe8be2` against a real Depaper server on Linux ARM64. Both sizes use the same desktop browser. The administrator opened the rule and expanded the action with the keyboard.

The server had no external network. A local test service received no requests before approval. After approval and a restart, it received one request for an invented letter. The title changed and the download still matched the original. Editing the rule paused suggestions again. Importing another letter did not contact the service.
