# Find paid invoices by amount

The filter combines two conditions. The total must be at least 10.00
and the invoice must be paid. Two of the three invented invoices match.
On a narrow screen, open **Filters** to get to **Custom fields**.

| Window | Light | Dark |
| --- | --- | --- |
| 1440 × 900 | ![Two matching invoices with the filter open](desktop-light.png) | ![The same filter in dark colors](desktop-dark.png) |
| 390 × 844 | ![Amount and payment status in one column](phone-light.png) | ![Both conditions and the group controls in dark colors](phone-dark.png) |

Chromium 161.0.8219.4 on Linux ARM64 showed the production web build
with the filter from `cfa82f153` and the document page from `37e0adafd`.
The running Depaper server used the Rust sources of `ea9df5ae0`. The
test created the account, invoices and field definitions through Depaper.
