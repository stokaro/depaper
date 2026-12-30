# Approval for external text recognition

On December 30, 2026, Chromium 161.0.8219.4 opened the configuration
of a temporary SQLite installation on a private loopback connection.
The server was built from tree `277ba6dc5` and the web interface from
the `web` directory at tree `d34d100f9` (web tree `687b027a0`).
The address and key were invented. The server had no external network.

The environment supplied an engine, an address, a key and the
workflow-only mode. The local approval was absent. The page explained
why the worker still used local OCR. It showed where the two hidden
values came from. The operator opened the service list with Space and
closed it with Escape. Focus stayed on the service field.

| View | Light | Dark |
| --- | --- | --- |
| Desktop, 1440 × 970 | [Light](1440-light.png) | [Dark](1440-dark.png) |
| Phone, 390 × 844 | [Light](390-light.png) | [Dark](390-dark.png) |

The page also fit at 320 × 700 without horizontal scrolling.
