import type { Terminal } from "@xterm/xterm";

/**
 * Keyboards on phones suggest, correct and swipe, so a word can change several
 * times while it is typed. Here the field that is typed into is compared before
 * and after every change, and only the difference is passed on.
 *
 * Returns what to call when something else was typed, such as an arrow, because
 * the text in the field isn't what stands before the cursor any more then.
 */
export function followField(
  field: HTMLTextAreaElement,
  around: HTMLElement,
  changed: (removed: number, added: string) => void,
): () => void {
  let before: string[] = [];
  const forget = () => {
    field.value = "";
    before = [];
  };

  around.addEventListener("beforeinput", (event) => {
    before = [...field.value];
    // Nothing would change here, but there may be something to delete there.
    if (!before.length && event.inputType === "deleteContentBackward") changed(1, "");
  }, true);
  around.addEventListener("input", (event) => {
    event.stopPropagation();
    const now = [...field.value];
    let same = 0;
    while (same < before.length && before[same] === now[same]) same++;
    const [removed, added] = [before.length - same, now.slice(same).join("")];
    before = now;
    changed(removed, added);
    if (added.includes("\n")) forget();
  }, true);
  for (const name of ["keypress", "compositionstart", "compositionupdate", "compositionend"]) {
    around.addEventListener(name, (event) => event.stopPropagation(), true);
  }
  return forget;
}

/** Whether the keyboard changes the field by itself, instead of pressing keys. */
export const changesField = (event: KeyboardEvent) => event.keyCode === 229 || event.isComposing;

/** xterm.js itself loses and doubles letters from keyboards on phones. */
export function followPhoneKeyboard(terminal: Terminal, around: HTMLElement): () => void {
  const forget = followField(terminal.textarea!, around, (removed, added) => {
    if (removed) terminal.input("\x7f".repeat(removed));
    if (added === "\n") terminal.input("\r");
    // Several lines from the clipboard shouldn't run before someone has seen them.
    else if (added.includes("\n")) terminal.paste(added);
    else if (added) terminal.input(added);
  });
  terminal.attachCustomKeyEventHandler((event) => {
    if (changesField(event)) return false;
    if (event.type === "keydown") forget();
    return true;
  });
  return forget;
}
