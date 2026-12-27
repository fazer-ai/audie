// Checks the signature of an update the way the installed app does before it opens it (minisign:
// Ed25519 over the BLAKE2b-512 of the file, and a second signature over the trusted comment).
import { createHash, createPublicKey, verify } from "node:crypto";
import { ReleaseError } from "./system";

/** What the DER form of an Ed25519 public key starts with. */
const DER_PREFIX = Buffer.from("302a300506032b6570032100", "hex");
const COMMENT = "trusted comment: ";

/** The key id as minisign prints it, from a key or a signature in base64. */
export function keyId(encoded: string): string {
  const id = secondLine(encoded).subarray(2, 10);
  return Buffer.from(id).reverse().toString("hex").toUpperCase();
}

/** The version the signature is bound to, if it is to any. Tauri writes it in the trusted comment,
 * which the second signature covers. */
export function signedVersion(signature: string): string | undefined {
  const comment = lines(signature)[2] ?? "";
  return /\bversion:(\S+)/.exec(comment)?.[1];
}

/** Throws unless `signature`, the content of a `.sig`, is of `data` by `publicKey`. Both are the
 * minisign file in base64, which is how Tauri keeps them. */
export function verifySignature(
  data: Uint8Array,
  signature: string,
  publicKey: string,
) {
  if (keyId(signature) !== keyId(publicKey)) {
    throw new ReleaseError(
      `signed by the key ${keyId(signature)}, not by ${keyId(publicKey)}`,
    );
  }
  const key = createPublicKey({
    key: Buffer.concat([DER_PREFIX, secondLine(publicKey).subarray(10)]),
    format: "der",
    type: "spki",
  });
  const signed = secondLine(signature);
  const hashed = signed.subarray(0, 2).toString() === "ED";
  const message = hashed
    ? createHash("blake2b512").update(data).digest()
    : data;
  if (!verify(null, message, key, signed.subarray(10))) {
    throw new ReleaseError("the signature is not of this file");
  }
  const [, , comment = "", second = ""] = lines(signature);
  const covered = Buffer.concat([
    signed.subarray(10),
    Buffer.from(comment.slice(COMMENT.length)),
  ]);
  if (
    !comment.startsWith(COMMENT) ||
    !verify(null, covered, key, Buffer.from(second, "base64"))
  ) {
    throw new ReleaseError("the comment of the signature was changed");
  }
}

function lines(encoded: string): string[] {
  return Buffer.from(encoded.trim(), "base64").toString().split(/\r?\n/);
}

function secondLine(encoded: string): Buffer {
  return Buffer.from(lines(encoded)[1] ?? "", "base64");
}
