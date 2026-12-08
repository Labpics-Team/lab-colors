import assert from "node:assert/strict";
import test from "node:test";
import { colorFamily, createColors, lcsFromSrgb, lcsInterpolate, lcsProjectSrgb, lcsToXyz } from "@labpics/colors";

test("an edited LCS ramp supplies ordinary palette colors without runtime handles", async () => {
  const pigment = await lcsFromSrgb("#ff3b30");
  const tone = await lcsFromSrgb([16, 16, 18]);
  const mixed = await lcsInterpolate(pigment, tone, 0.5);
  assert.equal(mixed.viewing, "average");
  assert.equal(mixed.jp, (pigment.jp + tone.jp) / 2);
  const mark = await lcsProjectSrgb({...pigment, jp: tone.jp, u: 0.12 * pigment.u, v: 0.12 * pigment.v});
  const mid = await lcsProjectSrgb(mixed);
  assert.deepEqual(mark, [22, 14, 13]);
  assert.notDeepEqual(mid, mark);
  const family = colorFamily({mark: {color: mark, fixed: true}, mid: {color: mid, fixed: true}}, {
    "fill-*": {on: "canvas", as: "surface"},
  });
  const palette = await createColors({surfaces: {canvas: "#ffffff"}, palette: {}, tokens: {}, families: [family]});
  try {
    for (const canvas of ["#ffffff", "#101012"]) {
      const frame = palette.resolve({surfaces: {canvas}});
      assert.equal(frame.ok, true);
      assert.deepEqual(frame.values["fill-mark"].rgb, mark);
      assert.deepEqual(frame.values["fill-mid"].rgb, mid);
    }
  } finally { palette.dispose(); }
});

test("XYZ inversion and explicit projection have different domains", async () => {
  const outside = {jp: 50, u: 0, v: 49, viewing: "average"};
  assert.ok((await lcsToXyz(outside)).z < 0);
  assert.equal((await lcsProjectSrgb(outside))[2], 0);
  const singular = {...outside, jp: 0};
  assert.equal(await lcsToXyz(singular), null);
  assert.deepEqual(await lcsProjectSrgb(singular), [0, 0, 0]);
  const dim = await lcsFromSrgb("#ff3b30", "dim");
  assert.equal(dim.viewing, "dim");
  assert.notEqual(dim.jp, (await lcsFromSrgb("#ff3b30")).jp);
  await assert.rejects(lcsInterpolate(outside, dim, 0.5), {code: "lcs_viewing_mismatch"});
  await assert.rejects(lcsInterpolate(outside, outside, 1.1), {code: "invalid_lcs_fraction"});
  await assert.rejects(lcsToXyz({...outside, jp: NaN}), {code: "invalid_lcs_point"});
  await assert.rejects(lcsProjectSrgb({...outside, u: "0"}), {code: "invalid_lcs_point"});
  await assert.rejects(lcsFromSrgb("#ff3b30", "dark"), {code: "invalid_lcs_viewing"});
});
