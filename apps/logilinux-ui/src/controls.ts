import type { ControlInfo } from "./types";

export const GESTURE_BUTTON_CID = 195;

// Control IDs mean the same on every Logitech device. Only add a name that is confirmed (Solaar's
// special_keys.py, Logitech's own documentation, or by pressing the key): a wrong name sends people
// to the wrong key.
const CONTROL_NAMES: Record<number, string> = {
  80: "Left Button",
  81: "Right Button",
  82: "Middle Button",
  83: "Back Button",
  86: "Forward Button",
  111: "Screen Lock",
  195: "Thumb Button", // Logitech calls it the gesture button
  196: "Wheel Mode Shift",
  199: "Brightness Down",
  200: "Brightness Up",
  215: "Virtual Gesture Button",
  224: "Task View",
  228: "Previous Track",
  229: "Play / Pause",
  230: "Next Track",
  231: "Mute Audio",
  232: "Volume Down",
  233: "Volume Up",
  253: "DPI Switch",
  259: "Dictation",
  264: "Emoji",
  265: "App Switch",
  266: "Screen Capture",
  278: "Insert",
  280: "Home",
  281: "End",
  282: "Page Up",
  283: "Page Down",
  284: "Mute Microphone",
  419: "Action Key",
  428: "Video On / Off",
  429: "AI Key", // pressed on a K980
  436: "AI Key",
};

export function controlName(cid: number, fallbackPrefix: string): string {
  return CONTROL_NAMES[cid] ?? `${fallbackPrefix} ${cid}`;
}

/** Can be remapped, and is a real button (0x80 marks virtual ones that nobody can press). */
export function isRemappable(control: ControlInfo): boolean {
  return (control.flags & 0x20) !== 0 && (control.flags & 0x80) === 0;
}
