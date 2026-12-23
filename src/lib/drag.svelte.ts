import type { Media } from "./timeline";

/** Presses that move less than this many pixels are clicks. */
const CLICK_SLOP = 4;

/** Something on its way to the timeline: library items, or files from Explorer. */
class Carried {
  media = $state.raw<Media | null>(null);
  /** Where the pointer is, in window pixels. */
  x = $state(0);
  y = $state(0);
  /** Files are not read until they are dropped, so only their kind is known. */
  kind = $state<"video" | "audio" | null>(null);
}

export const carried = new Carried();

interface Follow {
  /** The pointer moved, with the distance from where it was pressed. */
  move: (event: PointerEvent, dx: number, dy: number) => void;
  /** The pointer was released after moving. */
  drop?: () => void;
  /** The pointer was released without moving. */
  click?: (event: PointerEvent) => void;
  /** Always runs last, including after Escape. */
  end?: () => void;
}

/** Follows the pointer from a press until it is released. Escape cancels. */
export function follow(press: PointerEvent, { move, drop, click, end }: Follow, slop = CLICK_SLOP) {
  if (press.button !== 0) return;
  let moved = slop === 0;

  const onmove = (event: PointerEvent) => {
    const [dx, dy] = [event.clientX - press.clientX, event.clientY - press.clientY];
    moved ||= Math.hypot(dx, dy) > slop;
    if (moved) move(event, dx, dy);
  };
  const onup = (event: PointerEvent) => {
    if (moved) drop?.();
    else click?.(event);
    stop();
  };
  const onkey = (event: KeyboardEvent) => {
    // Shortcuts have to wait, since an undo could take away what is being held.
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape") stop();
  };
  const stop = () => {
    removeEventListener("pointermove", onmove);
    removeEventListener("pointerup", onup);
    removeEventListener("pointercancel", stop);
    removeEventListener("keydown", onkey, true);
    end?.();
  };
  addEventListener("pointermove", onmove);
  addEventListener("pointerup", onup);
  addEventListener("pointercancel", stop);
  addEventListener("keydown", onkey, true);
}
