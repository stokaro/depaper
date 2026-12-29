# When a tag moves during a save

Captured on December 29, 2026 with Chromium 161.0.8219.4 and Depaper at `1f21a3823` on SQLite. Both documents are invented.

The user chose to remove Office. After the last read and before the server received the change, another request moved Furniture under Office. Each save returned 409 and left the documents intact. The pictures show the decision before a second confirmation with the keyboard. In the narrow editor, **Show the field** brought the choice into view.

| Page | Desktop | Phone |
| --- | --- | --- |
| Two documents | [Light](bulk-desktop-light.png) and [dark](bulk-desktop-dark.png) at 1440 × 970 | [Light](bulk-phone-light.png) and [dark](bulk-phone-dark.png) at 390 × 844 |
| One document | [Light](single-desktop-light.png) and [dark](single-desktop-dark.png) at 1400 × 940 | [Light](single-phone-light.png) and [dark](single-phone-dark.png) at 390 × 844 |

After confirmation each save returned 200. Only Invoices remained on the edited documents.
