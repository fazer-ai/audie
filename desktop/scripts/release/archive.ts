// The archive the macOS app updates itself with.
import { gunzipSync, inflateRawSync } from "node:zlib";
import { ReleaseError } from "./system";

/** Throws unless `bytes` is one gzip member and nothing else. The updater reads only the first one
 * while tar reads them all, so with two of them this check would see an app that installs cut. */
export function checkSingleMember(bytes: Buffer) {
  const start = headerLength(bytes);
  let end: number;
  try {
    // Checks the sums that inflating by hand skips.
    gunzipSync(bytes);
    const { engine } = inflateRawSync(bytes.subarray(start), {
      info: true,
    }) as unknown as { engine: { bytesWritten: number } };
    // The sum and the size, 4 bytes each, come after the data.
    end = start + engine.bytesWritten + 8;
  } catch (error) {
    throw new ReleaseError(`the archive does not open: ${error}`);
  }
  if (end !== bytes.length) {
    throw new ReleaseError(
      `the archive has ${bytes.length - end} bytes after its first gzip member`,
    );
  }
}

/** RFC 1952: ten bytes, then the optional parts that the flags name. */
function headerLength(bytes: Buffer): number {
  if (bytes.length < 18 || bytes.readUInt16BE(0) !== 0x1f8b) {
    throw new ReleaseError("the archive is not gzip");
  }
  const flags = bytes.readUInt8(3);
  let at = 10;
  if (flags & 4) at += 2 + bytes.readUInt16LE(at);
  if (flags & 8) at = bytes.indexOf(0, at) + 1;
  if (flags & 16) at = bytes.indexOf(0, at) + 1;
  return flags & 2 ? at + 2 : at;
}

/** Throws unless all of `members` are inside the folder `app`. The updater drops the first folder of
 * each name, so one outside would land somewhere else in the installed app. */
export function checkMembers(members: string[], app: string) {
  const stray = members.find((name) => name.split("/")[0] !== app);
  if (members.length === 0 || stray !== undefined) {
    throw new ReleaseError(
      `the archive has ${stray ?? "nothing"} out of ${app}`,
    );
  }
}
