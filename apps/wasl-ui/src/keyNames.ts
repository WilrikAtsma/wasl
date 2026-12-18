// Names of Linux key and button codes (input-event-codes.h), for keyboards and mice of any brand.

const NAMED: Record<number, string> = {
  1: "Esc", 14: "Backspace", 15: "Tab", 28: "Enter", 57: "Space", 58: "Caps Lock",
  29: "Left Ctrl", 97: "Right Ctrl", 42: "Left Shift", 54: "Right Shift",
  56: "Left Alt", 100: "Right Alt (AltGr)", 125: "Left Super", 126: "Right Super", 127: "Menu",
  12: "-", 13: "=", 26: "[", 27: "]", 39: ";", 40: "'", 41: "`", 43: "\\", 51: ",", 52: ".", 53: "/", 86: "< >",
  69: "Num Lock", 70: "Scroll Lock", 99: "Print Screen", 119: "Pause",
  102: "Home", 103: "Up", 104: "Page Up", 105: "Left", 106: "Right", 107: "End", 108: "Down",
  109: "Page Down", 110: "Insert", 111: "Delete",
  113: "Mute", 114: "Volume Down", 115: "Volume Up", 163: "Next Track", 164: "Play / Pause",
  165: "Previous Track", 166: "Stop", 140: "Calculator", 142: "Sleep", 158: "Back", 159: "Forward",
  224: "Brightness Down", 225: "Brightness Up", 248: "Mic Mute",
  272: "Left Button", 273: "Right Button", 274: "Middle Button", 275: "Side Button",
  276: "Extra Button", 277: "Forward Button", 278: "Back Button", 279: "Task Button",
};

const LETTERS: [number, string][] = [
  [16, "QWERTYUIOP"],
  [30, "ASDFGHJKL"],
  [44, "ZXCVBNM"],
];

export function keyName(code: number): string {
  if (NAMED[code]) return NAMED[code];
  for (const [first, row] of LETTERS) {
    if (code >= first && code < first + row.length) return row[code - first];
  }
  if (code >= 2 && code <= 11) return String((code - 1) % 10); // 2..10 = 1..9, 11 = 0
  if (code >= 59 && code <= 68) return `F${code - 58}`;
  if (code === 87 || code === 88) return `F${code - 76}`;
  if (code >= 71 && code <= 83) return `Keypad ${"789-456+1230."[code - 71]}`;
  return `Key ${code}`;
}
