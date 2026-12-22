---
name: depaper-design-ux
description: "Design, implement or review Depaper's interface: document lists, filters, the document view, editing, import status, settings, dialogs, shortcuts, themes and accessibility. Covers the web interface first, and the choices that later desktop and mobile applications depend on."
---

# Design a familiar interface of our own

A paperless-ngx user should find their way at once. The interface is still ours: we write the markup, the styles, the icons and every sentence.

## Use the reference correctly

Follow [provenance](../depaper-provenance/SKILL.md). Look at a running instance, its screenshots and its documentation. Take the task, the flow, the layout idea and the place where people expect a function. Do not open the page's markup, stylesheets or scripts in developer tools, and do not copy labels, help texts, icons, illustrations or the logo. Common words such as "Tags" or "Save" are free.

## Decide

1. Name the action and its states: entry, selection, focus, loading, empty, success, failure, cancellation and the way back.
2. See how the reference solves the task, and how other strong tools do.
3. Prefer the familiar behavior. Depart from it when another one is clearly better, and record the reason. A difference that surprises an existing user goes into the migration guide ([#74](https://github.com/stokaro/depaper/issues/74)).

## Web first, other applications later

The first target is the server with its web interface. Desktop and mobile applications are a later target. Do not build for them now, and do not block them:

- Rules, permissions and validation live on the server. The interface shows them and does not own them.
- The web interface uses the same API as any other client. A function that only the web interface can reach is a defect, or a recorded decision.
- Nothing depends on hover or a wide window alone. The web interface works at phone width, by touch and by keyboard.
- Long work, such as an import, reports its state through the API, so that any client can show it.

This skill gets separate desktop and mobile guidance when that work starts.

## Quality bar

- **Clear**: a user can tell what is selected, what an action will affect and what happened.
- **Efficient**: filing a stack of new documents takes few steps, and common actions have a keyboard path and a bulk form.
- **Safe**: a destructive action names its scope and can be undone or confirmed.
- **Honest**: counts, progress and capabilities are real. Unbuilt functions are not shown.
- **Accessible**: visible focus, named controls, readable contrast in both themes, and nothing told by color alone.
- **Responsive**: a large archive stays usable, and a late answer never replaces newer state.

Keep long titles, Unicode, missing metadata and thousands of tags usable. Keep our texts in one place, so that they can be translated.

## Verify

Run the real server and browser with synthetic documents, and go through the changed flow with the keyboard as well. Commit real screenshots under `screenshots/<topic>/`, at desktop and phone width, in light and dark themes, with the source revision and the browser. Never commit screenshots of the reference. Then apply [verification](../depaper-verify/SKILL.md).
