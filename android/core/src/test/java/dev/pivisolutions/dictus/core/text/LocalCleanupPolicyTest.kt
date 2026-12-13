package dev.pivisolutions.dictus.core.text

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class LocalCleanupPolicyTest {
    @Test fun preservesFacts() {
        assertNull(LocalCleanupPolicy.accept("do not send 15 dollars", "Send 50 dollars.[[END]]"))
        assertNull(LocalCleanupPolicy.accept("do not send the report", "Do send the report.[[END]]"))
    }
    @Test fun rejectsTruncation() {
        assertNull(LocalCleanupPolicy.accept("send the report tomorrow", "Send the report"))
    }
    @Test fun permitsPunctuationAndFillers() {
        assertEquals("Please send the report tomorrow.", LocalCleanupPolicy.accept(SmartCleanup.edit("um please send the report tomorrow", english = true), "Please send the report tomorrow.[[END]]"))
    }
    @Test fun leavesUnknownLanguageFillersAlone() {
        assertEquals("Um exemplo", SmartCleanup.edit("Um exemplo"))
        assertNull(LocalCleanupPolicy.accept("Um exemplo", "Exemplo.[[END]]"))
    }

    @Test fun skipsModelForCompleteEditsAndOversizedInput() {
        val sample = "Meet Thursday, actually Friday."
        assertEquals(false, SmartCleanup.shouldEnhance(sample, SmartCleanup.edit(sample)))
        assertEquals(false, SmartCleanup.shouldEnhance("long", "x".repeat(901)))
        assertEquals(true, SmartCleanup.shouldEnhance("can you can you call", "can you call"))
    }

    @Test fun sharedDesktopAndroidCases() {
        checkNotNull(javaClass.getResourceAsStream("/dictation.tsv")).bufferedReader().useLines { lines ->
            lines.forEach { line ->
                val (kind, input, escaped) = line.split('\t')
                val expected = escaped.replace("\\n", "\n")
                when (kind) {
                    "smart" -> {
                        assertEquals(input, expected, SmartCleanup.edit(input))
                        assertEquals(input, expected, SmartCleanup.edit(expected))
                    }
                    "accept", "reject" -> assertEquals(input, kind == "accept",
                        LocalCleanupPolicy.accept(input, "$expected [[END]] [end of text]") != null)
                    else -> error("Unknown case $line")
                }
            }
        }
    }
}
