package pics.lab.colors.consumer

import org.json.JSONObject
import org.junit.Test
import pics.lab.colors.conformance.verifyProgramAuthoringV3

class AuthoringV3Test {
    @Test fun installedPackageAuthorsAndExecutesComputedColors() {
        val fixture = JSONObject(asset("program-authoring-v3.json"))
        check(fixture.getInt("schemaVersion") == 1)
        val outlines = JSONObject(asset("program-runtime-v1.json")).getJSONObject("materialOutline")
        verifyProgramAuthoringV3(fixture.keys().asSequence().filter { it != "schemaVersion" && it != "provenance" }
            .associateWith { fixture.getString(it) }, outlines.keys().asSequence().associateWith { key ->
                val rgb = outlines.getJSONArray(key)
                List(3) { rgb.getInt(it) }
            })
    }
}
