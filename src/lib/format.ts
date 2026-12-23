/** `1:05.25`, or `1:05` without `hundredths`. */
export function clock(seconds: number, hundredths = true): string {
  const total = Math.floor(seconds * 100 + 0.5);
  const whole = Math.floor(total / 100);
  const [hours, minutes] = [Math.floor(whole / 3600), Math.floor(whole / 60) % 60];
  const pad = (n: number) => String(n).padStart(2, "0");
  const start = hours ? `${hours}:${pad(minutes)}` : `${minutes}`;
  return `${start}:${pad(whole % 60)}${hundredths ? `.${pad(total % 100)}` : ""}`;
}

export function megabytes(bytes: number): string {
  const size = bytes / 1e6;
  return `${size < 100 ? size.toFixed(1) : Math.round(size)} MB`;
}
