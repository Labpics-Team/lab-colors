import itertools
from fractions import Fraction
import unittest

import numpy as np

from audit_cleanliness_spatial_decomposition import (
    ablate, chromatic_lightness, field_features, geometry_readout, lab,
    pairs_and_policy, pixel_uniform_features, GROUPS, STUDY_SHAPES,
)


class DecompositionTests(unittest.TestCase):
    def test_exact_orbit_formula_against_explicit_permutations(self):
        # 16 labelled placements of A, 15 of B; uniform remaining cells.
        cells = np.tile([60., 10., -20.], (16, 1))
        cells[0] = [30., -15., 30.]
        cells[1] = [90., 25., 0.]
        p = ablate(field_features(cells, 4), 16)["P"]
        orbit = []
        for i,j in itertools.permutations(range(16),2):
            new = np.tile(cells[2], (16,1))
            new[i],new[j] = cells[0],cells[1]
            orbit.append(field_features(new,4))
        np.testing.assert_allclose(p, np.mean(orbit,axis=0),atol=1e-14)
        np.testing.assert_allclose(ablate(field_features(cells[::-1],4),16)["P"],p,atol=1e-14)

    def test_dihedral_average_and_uniform_projection(self):
        for k in (4,16):
            cells = np.random.default_rng(20261129).uniform([20,-25,-30],[90,30,40],(k,k,3))
            f = field_features(cells.reshape(-1,3),k)
            forms = ablate(f,k*k)
            orbit = [field_features(np.rot90(m,i).reshape(-1,3),k)
                     for m in (cells,np.fliplr(cells)) for i in range(4)]
            np.testing.assert_allclose(forms["D"],np.mean(orbit,axis=0),atol=1e-14)
            np.testing.assert_allclose(forms["F"],forms["P"]+forms["A"],atol=1e-14)
            # Directly score every constant tile field; should agree with
            # the closed-form uniform-field expectation and pixel moments.
            flat = cells.reshape(-1,3)
            explicit = np.mean([field_features(np.tile(c,(16,1)),4) for c in flat],axis=0)
            np.testing.assert_allclose(forms["U"],explicit,atol=1e-14)
            np.testing.assert_allclose(pixel_uniform_features(flat),explicit,atol=1e-14)

    def test_uniform_has_no_arrangement_component(self):
        for k in (4,16):
            f = field_features(np.tile([50,10,-20],(k*k,1)),k)
            forms = ablate(f,k*k)
            for name in ("P","U","D"):
                np.testing.assert_allclose(forms[name],f,atol=1e-14)
            np.testing.assert_allclose(forms["A"],0,atol=1e-14)

    def test_srgb_white_and_neutral_hk(self):
        for w in ("D65","D50"):
            values = lab([[0,0,0],[255,255,255],[128,128,128]],w)
            np.testing.assert_allclose(values[:,1:],0,atol=1e-11)
            self.assertAlmostEqual(values[0,0],0)
            self.assertAlmostEqual(values[1,0],100)
            np.testing.assert_allclose(chromatic_lightness(values),values[:,0],atol=1e-11)
        values = np.array([[30,40,-20],[50,0,20],[90,0,-20],[70,0,0]])
        l,a,b = values.T
        hue = np.arctan2(b,a)
        direct = l+(2.5-.025*l)*(.116*np.abs(np.sin((hue-np.pi/2)/2))+.085)*np.hypot(a,b)
        np.testing.assert_allclose(chromatic_lightness(values),direct,atol=1e-12)

    def test_same_domain_cost_and_shared_rounding(self):
        scores = {"a":0,"b":1,"c":2}
        edges = {("a","b"),("b","a"),("b","c"),("c","b")}
        costs = {(a,b):1. for a,b in edges}
        outcomes = {"w":{"a":Fraction(1),"b":Fraction(2),"c":Fraction(3)}}
        result = pairs_and_policy(scores,edges,costs,outcomes,1)
        self.assertEqual(result["max"]["actions"],[("a","b"),("b","c")])
        self.assertEqual(result["max"]["denominator"],3)
        self.assertAlmostEqual(result["max"]["worlds"]["w"]["mean"],2/3)
        # Shared value b cancels. Only endpoints contribute printing radius.
        lo,hi=result["max"]["worlds"]["w"]["printing_interval"]
        self.assertAlmostEqual(hi-lo, 2/300)
        self.assertIsNone(pairs_and_policy(scores,edges,costs,outcomes,0)["pair_direction"])
        self.assertEqual(pairs_and_policy(scores,edges,costs,outcomes,0)["max"]["moves"],0)

    def test_shape_same_area_oracle(self):
        a,b = ("N9","X"),("N9","Y")
        ratios={s:"0.450" if i<4 else "0.500" for i,s in enumerate(STUDY_SHAPES)}
        rows={(s,g,p): (ratios[s],0 if p==a else (100 if i%2==0 else -100))
              for i,s in enumerate(STUDY_SHAPES) for g in GROUPS for p in (a,b)}
        result=geometry_readout(rows,[a,b],ratios,set())
        self.assertEqual(result["edges"],1)
        self.assertEqual(result["counts"],{"reversal":10,"same":4})
        self.assertEqual(result["oracle_shared_min_errors"],6)
        self.assertEqual(result["oracle_group_specific_min_errors"],6)
        self.assertEqual(geometry_readout(rows,[a,b],ratios,{"X"})["edges"],0)


if __name__=="__main__":
    unittest.main()
