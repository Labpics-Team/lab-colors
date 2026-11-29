"""Record and aggregation invariants; synthetic fixtures only."""
import copy
import json
import tempfile
import unittest
from pathlib import Path

from cleanliness_observer_pilot import (
    VERSION, canonical_response, design, first_seed, issue, load_records,
    read_roster, repeat_separation, summarize, validate_record, verify_issued,
    strict_load,
)

SEED = first_seed(1347)


def fixture(form=0, participant="a"*32, answer="tie"):
    spec = design(SEED, form, "fixture", participant)
    roster = {"schema":VERSION, "mode":"fixture", "issued":{
        participant:{"design":spec,"file":"pilot-001.html","html_sha256":"0"*64}}}
    record = {"schema": VERSION, "packet_id": spec["packet_id"], "seed": SEED, "form": form,
            "mode": "fixture", "participant_id": participant, "consent": True,
            "conditions": {"dpr": 1, "viewport_width": 1000, "viewport_height": 800,
                           "width_mm": None, "distance_cm": None,
                           "display_settings_confirmed": True, "interruptions": 0, "canvas_verified": True},
            "responses": [{"trial_id": t["trial_id"], "response": answer} for t in spec["trials"]]}
    return record, roster, spec


class ObserverPilotTests(unittest.TestCase):
    def test_assignment_binds_form_participant_template_and_mode(self):
        a = design(SEED, 0, "observer", "a"*32)
        b = design(SEED, 1, "observer", "a"*32)
        self.assertNotEqual(a["packet_id"], b["packet_id"])
        self.assertNotEqual(a["packet_id"], design(SEED,0,"observer","b"*32)["packet_id"])
        self.assertNotEqual(a["packet_id"], design(SEED,0,"fixture","a"*32)["packet_id"])
        self.assertEqual(a["pixel_hashes"], b["pixel_hashes"])
        self.assertEqual(len(a["template_sha256"]),64)
        self.assertGreaterEqual(repeat_separation(SEED),5)
        self.assertEqual([t["repeat"] for t in a["trials"]],[0]*16+[1]*4)
        for x,y in zip(a["trials"], b["trials"]):
            self.assertEqual(x["trial_id"],y["trial_id"])
            self.assertEqual(x["left"],y["right"])
            self.assertEqual(x["right"],y["left"])

    def test_fixture_cannot_enter_observer_analysis(self):
        r, roster, _ = fixture()
        with self.assertRaises(ValueError):
            validate_record(r,roster)
        self.assertEqual(validate_record(r,roster,"fixture")["mode"],"fixture")
        r["mode"]="observer"
        with self.assertRaises(ValueError):
            validate_record(r,roster)

    def test_tampering_and_missing_consent_fail(self):
        base, roster, _ = fixture()
        for change in (
            lambda r:r.update(packet_id="bad"), lambda r:r.update(consent=False),
            lambda r:r.update(form=1),lambda r:r.update(participant_id="b"*32),
            lambda r:r["responses"].pop(),lambda r:r["responses"].reverse(),
            lambda r:r["responses"][0].update(response="other"),
            lambda r:r["conditions"].update(width_mm=20),
            lambda r:r["conditions"].update(dpr=float("nan")),
            lambda r:r["conditions"].update(viewport_width=500),
            lambda r:r["conditions"].update(canvas_verified=False),
            lambda r:r.update(name="extra"),
        ):
            with self.subTest(change=change):
                r=copy.deepcopy(base);change(r)
                with self.assertRaises(ValueError):
                    validate_record(r,roster,"fixture")

    def test_duplicate_export_is_not_another_session(self):
        r,roster,_=fixture()
        with tempfile.TemporaryDirectory() as tmp:
            p,q=Path(tmp)/"a.json",Path(tmp)/"b.json"
            p.write_text(json.dumps(r));q.write_text(json.dumps(r))
            with self.assertRaises(ValueError):
                list(load_records([p,q],roster,"fixture"))
        with self.assertRaises(ValueError):
            strict_load('{"x":1,"x":2}')
        with self.assertRaises(ValueError):
            strict_load('{"x":NaN}')

    def test_response_decoding_ignores_left_right_counterbalance(self):
        for form in (0,1):
            _,_,spec=fixture(form)
            for t in spec["trials"]:
                c=spec["contrasts"]
                first,second=c[t["contrast"]]
                self.assertEqual(canonical_response(t,"tie",c),0)
                self.assertIsNone(canonical_response(t,"missing",c))
                first_side="left" if t["left"].endswith("/"+first+".png") else "right"
                second_side="right" if first_side=="left" else "left"
                self.assertEqual(canonical_response(t,first_side,c),-1)
                self.assertEqual(canonical_response(t,second_side,c),1)

    def test_ties_missing_and_repeat_have_distinct_roles(self):
        r,roster,spec=fixture()
        development=[p for p,part in spec["palettes"].items() if part=="development"]
        for t,answer in zip(spec["trials"],r["responses"]):
            if t["partition"]=="holdout":
                answer["response"]="right"
            elif t["contrast"]=="arrangement-at-fixed-edges" and t["repeat"]==1:
                answer["response"]="left"
            elif t["palette"]==development[0] and t["contrast"]=="checker-scale":
                answer["response"]="missing"
        out=summarize([(r,spec)],roster,"development","fixture")
        self.assertEqual(out["session_count"],1)
        self.assertEqual(len(out["cells"]),8)
        self.assertEqual(sum(sum(c["counts"].values()) for c in out["cells"]),8)
        self.assertEqual(out["repeat_consistency"],{"agree":0,"disagree":2,"missing":0})
        self.assertIsNone(out["observer_level"]["checker-scale"]["mean_signed_choice"])
        self.assertEqual(out["observer_level"]["boundary-density"]["mean_signed_choice"],0)
        self.assertTrue(all(c["palette"] in development for c in out["cells"]))

    def test_issued_roster_and_frozen_files(self):
        with tempfile.TemporaryDirectory() as tmp:
            p=Path(tmp)
            roster=issue(p,4,SEED,"fixture")
            self.assertEqual(len(roster["issued"]),4)
            self.assertEqual(sorted(e["design"]["form"] for e in roster["issued"].values()),[0,0,1,1])
            f=p/"PRIVATE-roster.json"
            self.assertEqual(verify_issued(f,"fixture"),4)
            e=next(iter(read_roster(f,"fixture")["issued"].values()))
            html=p/e["file"]
            content=html.read_text(encoding="utf-8")
            self.assertIn(e["design"]["packet_id"],content)
            self.assertEqual(content.count("data:image/png;base64,"),28)
            self.assertNotIn("__PILOT_PAYLOAD__",content)
            self.assertIn("connect-src 'none'",content)
            html.write_text(content+"x",encoding="utf-8")
            with self.assertRaises(ValueError):
                verify_issued(f,"fixture")
            with self.assertRaises(ValueError):
                issue(p,2,SEED,"fixture")


if __name__=="__main__":
    unittest.main()
