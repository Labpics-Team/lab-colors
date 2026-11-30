"""Compare condition means from the station photo pre-test in Vos, pp. 154–155."""
import argparse
from fractions import Fraction
from hashlib import sha256
from pathlib import Path
import re
from statistics import correlation

import pymupdf


PDF_SHA256 = "e5a5cd4fde935c65464d8490e00d9f8fa45d5eb2092ce1297db97108c9494d4d"


def open_vos_pdf(path):
    raw = Path(path).read_bytes()
    if sha256(raw).hexdigest() != PDF_SHA256:
        raise ValueError("Expected the University of Twente edition of the Vos thesis")
    return pymupdf.open(stream=raw, filetype="pdf")


def read_ratings(document):
    """Read the three printed means per recolouring and the alternative prose value."""
    table = document[155].get_text(sort=True).split("Table 6.3", 1)[1]
    row = re.compile(r"\b((?:Light|Dark) (?:blue|green|brown|red|grey)|White)\s+"
                     r"(\d\.\d{2})\s+\d\.\d{2}\s+(\d\.\d{2})\s+\d\.\d{2}\s+"
                     r"(\d\.\d{2})\s+\d\.\d{2}\s*$")
    lightness, cleanliness, pleasantness = {}, {}, {}
    for line in table.splitlines():
        match = row.search(line)
        if match:
            key = match[1].lower().replace(" ", "_")
            if key in lightness:
                raise ValueError(f"Duplicate Table 6.3 row: {key}")
            lightness[key], cleanliness[key], pleasantness[key] = map(Fraction, match.groups()[1:])
    if len(lightness) != 11:
        raise ValueError(f"Expected 11 Table 6.3 recolourings, found {len(lightness)}")

    prose = document[154].get_text(sort=True)
    match = re.search(r"more\s+clean\s+\(Mlightgreen\s*=\s*(\d\.\d{2}),", prose)
    if not match:
        raise ValueError("Missing light green cleanliness mean in the pre-test prose")
    prose_cleanliness = {**cleanliness, "light_green": Fraction(match[1])}
    return lightness, pleasantness, {"table": cleanliness, "prose": prose_cleanliness}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("vos_pdf", type=Path)
    args = parser.parse_args()
    with open_vos_pdf(args.vos_pdf) as document:
        lightness, _, cleanliness = read_ratings(document)
    print(f"Recolourings in Table 6.3: {len(lightness)}")
    for source, means in cleanliness.items():
        r = correlation(lightness.values(), [means[key] for key in lightness])
        print(f"{source}: light green clean = {float(means['light_green']):.2f}, "
              f"Pearson r(lightness, clean) = {r:.6f}")


if __name__ == "__main__":
    main()
