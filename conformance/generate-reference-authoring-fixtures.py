"""Independent LCPW encoder for reference-authoring byte vectors (no solver)."""

import argparse
import json
import struct
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]


def u32(value):
    return struct.pack("<I", value)


def reference_program(hierarchy):
    sections = [[] for _ in range(14)]
    members = [(10, 3, 5, 7, 68)]
    if hierarchy:
        members.append((20, 13, 15, 17, 102))
    for target, paint, occurrence, output, channel in members:
        sections[1].append(u32(target) + bytes([4, channel, channel, channel, 0, 0])
                           + struct.pack("<d", 2.0) + bytes([2]) + u32(occurrence) + bytes([0]))
        sections[6].append(u32(paint) + bytes([1]) + u32(target))
        sections[8].append(u32(occurrence) + u32(paint) + u32(4) + struct.pack("<ddB", 0.0, 0.0, 0))
        sections[13].append(u32(output) + u32(paint))
    sections[3].append(composition_payload(
        [row[0] for row in members], [(2, [255, 255, 255])]))
    sections[4].append(u32(2))
    sections[7].append(u32(4) + bytes([1]) + u32(2))
    if hierarchy:
        sections[11].append(u32(30) + bytes([13]) + u32(2) + u32(5) + u32(15))
    for _, _, occurrence, _, _ in members:
        sections[11].append(u32(occurrence + 1) + bytes([9]) + u32(occurrence) + bytes([1]))
    return encode(sections)


def encode(sections):
    payload = b"".join(u32(len(section)) + b"".join(section) for section in sections)
    return b"LCPW" + struct.pack("<HI", 3, 10 + len(payload)) + payload


def mixed_pair_program():
    sections = [[] for _ in range(14)]
    sections[0].append(u32(6) + bytes([0, 0, 0]))
    sections[3].append(struct.pack("<HII", 7, 0, 2) + u32(1) + bytes([255] * 3)
                       + u32(9) + bytes([0] * 3))
    for port, surface, target, paint, occurrence, alpha, material in [
        (1, 2, 3, 4, 5, 7, 8), (9, 10, 11, 12, 13, 14, 15),
    ]:
        sections[1].append(struct.pack("<IBI", target, 1, 6))
        sections[4].append(u32(port))
        sections[5].append(struct.pack("<Id", alpha, 0.0))
        sections[6].extend([struct.pack("<IBI", paint, 1, target), struct.pack("<IBII", material, 2, paint, alpha)])
        sections[7].append(struct.pack("<IBI", surface, 1, port))
        sections[8].append(struct.pack("<IIIddB", occurrence, material, surface, 0.0, 0.0, 0))
    sections[11] = [struct.pack("<IBII", 16, 15, 5, 13), struct.pack("<IBIIdd", 17, 14, 5, 13, 0.25, 2),
                    struct.pack("<IBII", 18, 15, 13, 5)]
    sections[13].append(struct.pack("<II", 19, 8))
    return encode(sections)


def composition_payload(targets, reference=None, materials=(), choices=(), relation_reference=None):
    tag = 7 if relation_reference is not None else 5 if reference is None else 6
    flags = (0x10 if materials else 0) | (0x20 if choices else 0) | (0x40 if relation_reference is not None else 0)
    payload = struct.pack("<HI", tag | flags, len(targets)) + b"".join(u32(target) for target in targets)
    if reference is not None:
        payload += u32(len(reference))
        payload += b"".join(u32(port) + bytes(rgb) for port, rgb in reference)
    if relation_reference is not None:
        payload += u32(len(relation_reference))
        payload += b"".join(u32(target) + bytes(rgb) for target, rgb in relation_reference)
    if materials:
        payload += u32(len(materials)) + b"".join(u32(port) for port in materials)
    if choices:
        payload += u32(len(choices))
        for port, alternatives in choices:
            payload += u32(port)
            if isinstance(alternatives, int):
                payload += bytes([2, alternatives])
            else:
                payload += bytes([1]) + u32(len(alternatives))
                payload += b"".join(struct.pack("<d", value) for value in alternatives)
    return payload


def composition(targets, reference=None, materials=(), choices=(), relation_reference=None):
    sections = [[] for _ in range(14)]
    sections[3].append(composition_payload(
        targets, reference, materials, choices, relation_reference))
    return encode(sections)


def clean_preference():
    sections = [[] for _ in range(14)]
    sections[1].append(
        u32(3) + bytes([4, 0, 199, 64]) + bytes([0, 16])
        + struct.pack("<dd", 0.01, 2.0) + bytes([1]) + u32(5) + bytes([0]))
    sections[3].append(composition_payload([3]))
    sections[4].append(u32(1))
    sections[6].append(u32(4) + bytes([1]) + u32(3))
    sections[7].append(u32(2) + bytes([1]) + u32(1))
    sections[8].append(u32(5) + u32(4) + u32(2) + struct.pack("<ddB", 0.0, 0.0, 0))
    sections[13].append(u32(6) + u32(4))
    return encode(sections)


def tone_program(tone, appearance=1, character=None, sample=None):
    sections = [[] for _ in range(14)]
    if sample is not None:
        current, original, swatch = sample
        anchor = bytes([6, *current, *original, *swatch])
    elif character is None:
        anchor = bytes([4, 68, 68, 68])
    else:
        strength, at = character
        anchor = struct.pack("<4BdB", 5, 255, 59, 48, strength, at is not None) + bytes(at or ())
    sections[1].append(u32(21) + anchor + bytes([0, 0]) + struct.pack("<d", 2.0)
                       + bytes([appearance]) + u32(61) + tone)
    reference = appearance in (2, 4)
    selection = bytes([7 if reference else 5, 0]) + u32(1) + u32(21)
    if reference:
        selection += u32(1) + u32(31) + bytes([255, 255, 255])
    sections[3].append(selection)
    sections[4].append(u32(31))
    sections[6].append(u32(41) + bytes([1]) + u32(21))
    sections[7].append(u32(51) + bytes([1]) + u32(31))
    sections[8].append(u32(61) + u32(41) + u32(51) + struct.pack("<ddB", 0.0, 0.0, 0))
    sections[13].append(u32(91) + u32(41))
    return encode(sections)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="compare committed vectors without rewriting them")
    arguments = parser.parse_args()
    path = ROOT / "conformance/program-authoring-v3.json"
    fixture = json.loads(path.read_text(encoding="utf-8"))
    original = fixture.copy()
    # Same contextual target and field order, with fractions of the current pigment's chroma.
    contextual = bytes.fromhex(fixture["contextual"])
    absolute = struct.pack("<B5d", 0x07, 12, 0.02, 0.35, 0.2, 0.9)
    relative = struct.pack("<B5d", 0x0D, 12, 2 / 3, 1, 0.2, 0.9)
    if contextual.count(absolute) != 1:
        raise SystemExit("contextual vector needs one absolute chroma identity")
    fixture["relativeChroma"] = contextual.replace(absolute, relative).hex()
    pigment_sets = [[] for _ in range(14)]
    palette = u32(3) + bytes([1, 128, 255, 128, 1, 255, 128, 255, 1])
    pigment_sets[1] = [
        u32(21) + bytes([3, 3]) + palette + bytes([30, 31, 32]) + struct.pack("<d", 1.5),
        u32(22) + bytes([4, 17, 18, 19, 2]) + palette + bytes([0]) + struct.pack("<dBB", 2.0, 0, 0),
    ]
    fixture["pigmentSets"] = encode(pigment_sets).hex()
    fixture["cleanPreference"] = clean_preference().hex()
    fixture["referenceSingleton"] = reference_program(False).hex()
    hierarchy = reference_program(True)
    if hierarchy != (ROOT / "crates/labcolors-core/tests/fixtures/reference-hierarchy.lcpw").read_bytes():
        raise SystemExit("reference-hierarchy.lcpw differs from independent encoder")
    fixture["referenceHierarchy"] = hierarchy.hex()
    fixture["referenceEmpty"] = composition([], []).hex()
    targets = [0x01020304, 0xFFFFFFFF, 0]
    reference = [(0x10203040, [1, 128, 255]), (0xFFFFFFFF, [254, 129, 0])]
    fixture["compose"] = composition(targets).hex()
    fixture["composeReference"] = composition(targets, reference).hex()
    fixture["composeMaterials"] = composition(targets, materials=[3, 0xFFFFFFFF]).hex()
    fixture["composeMaterialsReference"] = composition(targets, reference, [3, 0xFFFFFFFF]).hex()
    choices = [(4, [0.90123, 0.5]), (9, 42)]
    fixture["composeOpacityChoices"] = composition(targets, reference, [3, 0xFFFFFFFF], choices).hex()
    fixture["composeStableRelations"] = composition(targets, reference, [3, 0xFFFFFFFF], choices,
        [(0xFFFFFFFF, [200, 70, 0]), (0x01020304, [10, 170, 140]), (0, [53, 78, 210])]).hex()
    fixture["composeEmpty"] = composition([]).hex()
    fixture["composeReferenceEmpty"] = composition([], []).hex()
    pair = [[] for _ in range(14)]
    pair[11].append(struct.pack("<IBIIdd", 0x01020304, 14, 0x10203040, 0xFFFFFFFF, 0.0, 0.75))
    fixture["visiblePairSeparation"] = encode(pair).hex()
    pair[11] = [struct.pack("<IBII", 0x01020304, 15, 0x10203040, 0xFFFFFFFF)]
    fixture["referencePairSeparation"] = encode(pair).hex()
    backdrop = [[] for _ in range(14)]
    for constraint, occurrence, lower, upper in [
        (0x01020304, 0x10203040, 0.375, 3.25),
        (0xFFFFFFFF, 0x80706050, 0.0, 1.0),
        (0, 0xFFFFFFFF, 1.0, float.fromhex("0x1.fffffffffffffp+1023")),
    ]:
        backdrop[11].append(struct.pack("<IBIdd", constraint, 17, occurrence, lower, upper))
    fixture["referenceBackdropSeparation"] = encode(backdrop).hex()
    fixture["mixedPairSeparations"] = mixed_pair_program().hex()
    for name, kind in [("visibleLightnessOrder", 16), ("visibleContrastOrder", 18)]:
        order = [[] for _ in range(14)]
        for constraint, first, second, allow_ties in [
            (0x01020304, 0x10203040, 0xFFFFFFFF, False),
            (0x01020305, 0xFFFFFFFF, 0x80706050, False),
            (0x01020306, 0x10203040, 0x80706050, True),
        ]:
            order[11].append(struct.pack("<IBIIB", constraint, kind, first, second, allow_ties))
        fixture[name] = encode(order).hex()
    fixture["backdropTone"] = tone_program(bytes([2]) + u32(2) + struct.pack("<dddd", 0, 1, 1, 0)).hex()
    fixture["referenceVisibleTone"] = tone_program(bytes([5]), appearance=2).hex()
    fixture["referenceVisibleToneHueChroma"] = tone_program(bytes([5]), appearance=4).hex()
    fixture["derivedCharacter"] = tone_program(bytes([0]), appearance=3, character=(0.12, [16, 16, 18])).hex()
    fixture["sampledCharacter"] = tone_program(bytes([0]), appearance=3,
        sample=([36, 101, 169], [255, 59, 48], [247, 204, 200])).hex()
    fixture["derivedCharacterReferenceTone"] = tone_program(bytes([5]), appearance=4, character=(0.7, None)).hex()
    # Three mixed knots: 0 -> white, red -> gray 34, white -> 0.
    knots = (u32(3) + struct.pack("<Bd3B", 2, 0, 255, 255, 255)
             + bytes([3, 255, 0, 0, 34, 34, 34]) + struct.pack("<4Bd", 1, 255, 255, 255, 0))
    fixture["sampledBackdropTone"] = tone_program(bytes([4]) + knots).hex()
    fixture["sampledInputTone"] = tone_program(bytes([3]) + u32(31) + knots).hex()
    if arguments.check:
        if original != fixture:
            raise SystemExit("reference-authoring vectors differ; regenerate with this script")
        print("Reference-authoring vectors match the independent encoder and Rust fixture")
    else:
        path.write_text(json.dumps(fixture, indent=2) + "\n", encoding="utf-8")
