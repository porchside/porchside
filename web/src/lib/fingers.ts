/**
 * What fingers on a phone or tablet mean on the screen of a computer.
 *
 * Usually, a tap clicks where it is, one finger scrolls, and holding still for a
 * moment is the right button, or drags if the finger moves after that. As a
 * touchpad, one finger moves the pointer instead, two scroll, and a tap clicks
 * where the pointer is. Two fingers always zoom.
 */
interface Does {
  touchpad: () => boolean;
  /** Where something on the page is on the computer's screen. */
  find: (x: number, y: number) => { x: number; y: number };
  point: (x: number, y: number, buttons?: number) => void;
  /** Moves the pointer by a distance on the page, and returns where it is. */
  move: (x: number, y: number, buttons: number) => void;
  /** Where the pointer is on the computer's screen. */
  pointer: () => { x: number; y: number };
  wheel: (x: number, y: number) => void;
  zoom: (by: number, x: number, y: number, moved: { x: number; y: number }) => void;
}

const [HOLD, TAP, STEP] = [450, 10, 28];

export function followFingers(element: HTMLElement, does: Does): () => void {
  const fingers = new Map<number, { x: number; y: number }>();
  let first = { x: 0, y: 0 };
  let most = 0;
  let moved = false;
  let holding = false;
  let zooming = false;
  let rest = { x: 0, y: 0 };
  let timer: ReturnType<typeof setTimeout> | undefined;

  const middle = () => {
    const all = [...fingers.values()];
    const sum = all.reduce((sum, { x, y }) => ({ x: sum.x + x, y: sum.y + y }), { x: 0, y: 0 });
    return { x: sum.x / all.length, y: sum.y / all.length };
  };
  const apart = () => {
    const [one, other] = [...fingers.values()];
    return other ? Math.hypot(one.x - other.x, one.y - other.y) : 0;
  };
  const scroll = (x: number, y: number) => {
    rest = { x: rest.x - x, y: rest.y - y };
    const steps = { x: Math.trunc(rest.x / STEP), y: Math.trunc(rest.y / STEP) };
    rest = { x: rest.x - steps.x * STEP, y: rest.y - steps.y * STEP };
    does.wheel(steps.x, steps.y);
  };
  const click = (button: number) => {
    const { x, y } = does.touchpad() ? does.pointer() : does.find(first.x, first.y);
    for (const buttons of [0, button, 0]) does.point(x, y, buttons);
  };

  function down(event: PointerEvent) {
    // What lies on top of the screen, such as a form, is touched as usual.
    if (event.pointerType !== "touch" || (event.target as Element).closest(".card")) return;
    event.preventDefault();
    element.setPointerCapture(event.pointerId);
    fingers.set(event.pointerId, { x: event.clientX, y: event.clientY });
    most = Math.max(most, fingers.size);
    clearTimeout(timer);
    if (fingers.size > 1) return;
    first = { x: event.clientX, y: event.clientY };
    [most, moved, holding, zooming] = [1, false, false, false];
    rest = { x: 0, y: 0 };
    timer = setTimeout(() => {
      holding = true;
      navigator.vibrate?.(15);
    }, HOLD);
  }

  function move(event: PointerEvent) {
    const finger = fingers.get(event.pointerId);
    if (!finger) return;
    const [center, distance] = [middle(), apart()];
    fingers.set(event.pointerId, { x: event.clientX, y: event.clientY });
    const now = middle();
    const by = { x: now.x - center.x, y: now.y - center.y };
    if (!moved && fingers.size === 1 && Math.hypot(event.clientX - first.x, event.clientY - first.y) < TAP) return;
    if (!moved && holding && !does.touchpad()) {
      const start = does.find(first.x, first.y);
      does.point(start.x, start.y);
      does.point(start.x, start.y, 1);
    }
    moved = true;
    clearTimeout(timer);
    if (fingers.size >= 2) {
      const factor = distance ? apart() / distance : 1;
      // Fingers that scroll never stay exactly as far apart as they were.
      zooming ||= Math.abs(factor - 1) > 0.025;
      if (zooming) does.zoom(factor, now.x, now.y, by);
      else scroll(by.x, by.y);
    } else if (most > 1) return;
    else if (does.touchpad()) does.move(by.x, by.y, holding ? 1 : 0);
    else if (holding) {
      const { x, y } = does.find(event.clientX, event.clientY);
      does.point(x, y, 1);
    } else scroll(by.x, by.y);
  }

  function up(event: PointerEvent) {
    if (!fingers.delete(event.pointerId)) return;
    clearTimeout(timer);
    if (fingers.size) return;
    if (moved && holding) {
      const { x, y } = does.pointer();
      does.point(x, y);
    } else if (!moved && event.type === "pointerup") click(holding || most === 2 ? 4 : 1);
  }

  element.addEventListener("pointerdown", down);
  element.addEventListener("pointermove", move);
  element.addEventListener("pointerup", up);
  element.addEventListener("pointercancel", up);
  return () => clearTimeout(timer);
}
