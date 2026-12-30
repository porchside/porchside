import type { Terminal } from "@xterm/xterm";

/**
 * Keyboards on phones suggest, correct and swipe, so a word can change several
 * times while it is typed. xterm.js loses and doubles letters then. Here the
 * field that is typed into is compared before and after every change instead,
 * and the terminal gets the difference.
 *
 * Returns what to call when something else was typed, such as an arrow, because
 * the text in the field isn't what stands before the cursor any more then.
 */
export function followPhoneKeyboard(terminal: Terminal, around: HTMLElement): () => void {
  const field = terminal.textarea!;
  let before: string[] = [];
  const forget = () => {
    field.value = "";
    before = [];
  };

  around.addEventListener("beforeinput", () => (before = [...field.value]), true);
  around.addEventListener("input", (event) => {
    event.stopPropagation();
    const now = [...field.value];
    let same = 0;
    while (same < before.length && before[same] === now[same]) same++;
    const [removed, added] = [before.length - same, now.slice(same).join("")];
    before = now;
    if (removed) terminal.input("\x7f".repeat(removed));
    if (added === "\n") terminal.input("\r");
    // Several lines from the clipboard shouldn't run before someone has seen them.
    else if (added.includes("\n")) terminal.paste(added);
    else if (added) terminal.input(added);
    if (added.includes("\n")) forget();
  }, true);
  for (const name of ["keypress", "compositionstart", "compositionupdate", "compositionend"]) {
    around.addEventListener(name, (event) => event.stopPropagation(), true);
  }
  terminal.attachCustomKeyEventHandler((event) => {
    // This number means that the keyboard changes the field by itself.
    if (event.keyCode === 229) return false;
    if (event.type === "keydown") forget();
    return true;
  });
  return forget;
}
