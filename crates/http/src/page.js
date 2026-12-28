// Shows a typed password, and hides it again. The pages work without this script, so the button is hidden without it.
for (const button of document.querySelectorAll(".show")) {
  const input = document.getElementById(button.getAttribute("aria-controls"));
  const show = (isShown) => {
    // The browser moves the cursor when the type changes.
    const { selectionStart, selectionEnd } = input;
    input.type = isShown ? "text" : "password";
    button.setAttribute("aria-pressed", isShown);
    if (document.activeElement === input) input.setSelectionRange(selectionStart, selectionEnd);
  };
  // The cursor stays in the field, and a phone keeps its keyboard.
  button.addEventListener("mousedown", (event) => event.preventDefault());
  button.addEventListener("click", () => show(input.type === "password"));
  // A browser can keep what stands in a usual field when the form goes to the server.
  input.form.addEventListener("submit", () => show(false));
  addEventListener("pageshow", () => show(false));
  button.hidden = false;
}
