"""The sound the app keeps, in the only format the player of Windows takes."""
import array, struct, sys, wave
data = open(sys.argv[1], "rb").read()
at, fmt = 12, None
while at < len(data):
    name, size = data[at:at + 4], struct.unpack("<I", data[at + 4:at + 8])[0]
    if name == b"fmt ":
        fmt = struct.unpack("<HHIIHH", data[at + 8:at + 24])
    if name == b"data":
        raw = data[at + 8:at + 8 + size]
    at += 8 + size + size % 2
print("format", fmt)
kind, channels, rate, _, _, bits = fmt
if bits == 32:
    raw = array.array("h", (int(max(-1, min(1, x)) * 32767) for x in array.array("f", raw[:len(raw) // 4 * 4]))).tobytes()
with wave.open(sys.argv[2], "wb") as out:
    out.setparams((channels, 2, rate, 0, "NONE", ""))
    out.writeframes(raw)
print("seconds", len(raw) / 2 / channels / rate)
