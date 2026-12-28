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
kind, channels, rate, _, block, bits = fmt
if kind != 17 or channels != 1:
    sys.exit("another format")
# IMA ADPCM, one channel.
STEPS = [7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767]
MOVE = [-1, -1, -1, -1, 2, 4, 6, 8]
pcm = array.array("h")
for start in range(0, len(raw) - 4, block):
    part = raw[start:start + block]
    value, index = struct.unpack("<hB", part[:3])
    pcm.append(value)
    for byte in part[4:]:
        for code in (byte & 15, byte >> 4):
            step = STEPS[index]
            change = step >> 3
            if code & 1: change += step >> 2
            if code & 2: change += step >> 1
            if code & 4: change += step
            value = max(-32768, min(32767, value - change if code & 8 else value + change))
            index = max(0, min(88, index + MOVE[code & 7]))
            pcm.append(value)
raw = pcm.tobytes()
with wave.open(sys.argv[2], "wb") as out:
    out.setparams((channels, 2, rate, 0, "NONE", ""))
    out.writeframes(raw)
print("seconds", len(raw) / 2 / channels / rate)
