# Edit the pages of a PDF

Chromium 161.0.8219.4 on Linux arm64 with a production web build and a debug Depaper server. The Git trees for this trial were `web` at `7aaaa6bc9b54` and `crates` at `cee6b5bbbf34`. Both files were invented for tests.

## Split one scan into two documents

The dashed line ends the first part. The second page turns 90 degrees. The last page keeps its orientation. Both new documents kept the tag of the original. The editor also fit at 320 pixels without horizontal scrolling.

| Theme | 1440 × 900 | 390 × 844 |
| --- | --- | --- |
| Light | ![Split after the first page](plan-1440-light.png) | ![Page controls on a phone](plan-390-light.png) |
| Dark | ![Review the second page and its angle](plan-1440-dark.png) | ![Find the split on a narrow screen](plan-390-dark.png) |

## Confirm before sending

The left dialog keeps the original and copies its fields. The right one explains who can read a new version of a protected PDF. The original still needs its password.

| Two new documents | One new version |
| --- | --- |
| ![Confirm the split and review the choices](confirm-390-light.png) | ![Check access before removing the password](unlock-390-dark.png) |
