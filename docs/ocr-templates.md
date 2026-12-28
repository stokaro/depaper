# Read fields from a form

An OCR template works best when many pages put the same information in the same place. For example, each service report might have the company name at the top and the report number on the right. Mark a rectangle, called a zone, for each piece of text.

## Try one zone

1. Open **OCR templates** and choose **New OCR template**. Give the template a name such as **Boiler service**. Turn off **Use this template for new documents** while you try it. For the text rule, choose **Any word** and enter a distinctive word such as `Marlowe`.
2. Find an example by title in **Sample document**. Check the date and page before drawing. Changing the sample keeps the zones.
3. Drag around just the company name. Drag the middle to move the box or a handle to resize it. Escape cancels a drag. On a touch screen, turn on **Pan page** to scroll an enlarged page, then turn it off to draw.
4. Under **Zones**, enter **Company name** as the **Zone name** and choose **Title** under **Write to**. For English use `eng`. To read more than one language, enter installed codes such as `eng+deu`.
5. Choose **Test zone**. Compare **Raw text** with the page and **Result** with the value you want. A test reads the displayed version and leaves the document alone.

![The selected heading on a service report and the matching raw text and result](../screenshots/ocr-templates/zone-result.png)

With the keyboard, open **Zones** and choose **Add zone**. Focus the rectangle and use the arrow keys to move it. Hold Shift to move ten pixels per step. Set **Left**, **Top**, **Width** and **Height** for exact placement. Zoom changes the display only.

## Check the value

- Use **Last page** for a total on forms of different lengths.
- For a date like `2026-03-17`, choose **Read a date** and enter `%Y-%m-%d` under **Date format**.
- For a four-digit code, keep only the code inside the rectangle. Choose **Numeric** and enter `^\d{4}$` under **Validation pattern**. Test a five-digit example too. A pattern checks the whole result. It cannot pick the right number out of several numbers.
- If a box reads `Lot 4 of 7`, Depaper leaves the field unchanged. Even **Numeric** refuses to turn those two numbers into `47`, which paperless-ngx v3.6.3 can do. A space can separate groups of thousands when the first language allows it, as in French `4 700`. To combine two values on purpose, draw two boxes and give the field a format such as `{row}{column}`.
- If two zones go to the same field, give them distinct names. Under **Template**, use **Combine zones** to arrange them, for example `{Company name} / {Report number}`. Otherwise the zone order decides.
- If the sample is unavailable, choose another document you can view. If a custom field was deleted, choose another destination for that zone before replacing the zones.

## Use the template

Save the template. Open one document and choose **Actions** → **Read form fields …**. Choose the saved template to try it once. This works even if the template is off or its rule does not match. **Read fields** can replace existing values on the main document, including when you choose an older version. Check the fields when the task finishes.

To run automatically, check the text rule and access rights under **Template**, turn on **Use this template for new documents** and save. Test a different example before using the action on a selection. The selection uses the newest file of each document. See [which templates run and which values win](imports.md#ocr-templates).
