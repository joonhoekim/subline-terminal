// A picture or a file of this device on its way to the computer.

import { words } from "./words.js";

/** Why a file was not taken, in words for whoever sent it. */
export class NotTaken extends Error {}

/** Sends `file`, no larger than `limit`: its path on the computer as a word to be typed, and
    whether the place it was taken was removed. */
export async function sendFile(file, { key, limit, signal }) {
  if (file.size > limit) throw new NotTaken(words.fileLarge(file.name, Math.floor(limit / (1 << 20))));
  let response;
  try {
    response = await fetch("/api/file", {
      method: "POST",
      headers: { "Content-Type": "application/octet-stream", "X-Subline-Key": key, "X-Subline-Name": encodeURIComponent(file.name.toWellFormed?.() ?? file.name) },
      body: file,
      cache: "no-store",
      signal,
    });
  } catch {
    throw new NotTaken(signal.aborted ? words.fileStopped : words.fileLost(file.name));
  }
  const told = await response.json().catch(() => ({}));
  if (response.ok) return told;
  const why = {
    size: () => words.fileLarge(file.name, Math.floor(limit / (1 << 20))),
    damaged: () => words.fileDamaged(file.name),
    busy: () => words.fileBusy,
    input: () => words.fileMay,
  }[told.refused];
  throw Object.assign(new NotTaken(why?.() ?? words.fileRefused(file.name)), { status: response.status });
}

/** What is said of files once their paths are typed: of pictures, whether their place went. */
export function saidOf(files, told) {
  const shot = (file) => /^(image|video)\//.test(file.type);
  if (told.some((t) => t.place_removed)) {
    return files.some((file, i) => shot(file) && !told[i].place_removed) ? words.filesTypedSome : words.filesTypedNoPlace;
  }
  return files.some(shot) ? words.filesTypedAsIs : words.filesTyped;
}
