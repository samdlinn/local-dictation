package dev.pivisolutions.dictus.core.text

/** Deterministic English edits. No model, network or Android services. */
object SmartCleanup {
    private const val DAY = "monday|tuesday|wednesday|thursday|friday|saturday|sunday"
    private val date = Regex(
        """(?i)\b(weekend|$DAY)[.,]?\s+(?:i\s+mean|sorry,?\s+i\s+mean|actually),?\s+($DAY)(\s+(?:morning|afternoon|evening|night))?([.!?]?)$"""
    )
    private val list = Regex(
        """(?i)^((?:my |the )?(?:shopping|grocery|packing|to-do) list(?: is)?):? +([a-z -]+(?:, +[a-z -]+){2,})\.?$"""
    )
    private val restarts = listOf("I wanted to", "I want to", "I would like to", "can you", "could you", "we need to", "the")
        .map { Regex("""(?i)\b($it)(?: +$it)+\b""") }
    private val negatives = setOf("not", "never", "no", "except", "cannot")
    private val ambiguous = setOf("and", "or", "but", "not", "except", "no", "then")
    private val filler = Regex("""(?i)^(?:(?:um|uh)[,.]? +)+(?=[a-z])""")

    private fun capitalize(s: String) = s.replaceFirstChar { it.uppercaseChar() }

    private fun correctDate(text: String): String {
        val match = date.find(text) ?: return text
        val prefix = text.take(match.range.first)
        if (LocalCleanupPolicy.words(prefix).any { it in negatives || it.endsWith("n't") }) return text
        val (old, replacement, time, end) = match.destructured
        val day = replacement.lowercase()
        if (old.equals("weekend", true) &&
            (!prefix.endsWith("this ", true) || day !in listOf("saturday", "sunday"))) return text
        return capitalize(prefix + capitalize(day) + time + end.ifEmpty { "." })
    }

    private fun formatList(text: String): String {
        val match = list.matchEntire(text) ?: return text
        val items = match.groupValues[2].split(", ").map { it.trim() }.toMutableList()
        if (items.last().startsWith("and ", true)) items[items.lastIndex] = items.last().drop(4).trim()
        if (items.any { item ->
            val words = item.lowercase().split(" ")
            item.isEmpty() || words.size > 4 || words.any { it in ambiguous }
        }) return text
        return capitalize(match.groupValues[1]) + ":\n- " + items.joinToString("\n- ") { capitalize(it) }
    }

    fun shouldEnhance(input: String, smart: String): Boolean =
        smart.isNotBlank() && smart.length <= 900 && smart.toByteArray().size <= 900 &&
            "[[END]]" !in smart && "<|" !in smart && '\n' !in smart && '\r' !in smart &&
            !(input != smart && smart.last() in ".!?")

    fun edit(input: String, english: Boolean = false): String {
        if (input.length > 32000 || input.any { it in "\n\r@/\\_\"\u0060" }) return input
        var text = if (english) input.trim().replace(filler, "") else input.trim()
        for (pattern in restarts) {
            text = pattern.replace(text) {
                val first = it.groupValues[1]
                if (first.equals("the", true) && " The" in it.value) it.value else first
            }
        }
        text = formatList(correctDate(text))
        if (text == input.trim() || LocalCleanupPolicy.protectedTokens(input) != LocalCleanupPolicy.protectedTokens(text)) return input
        return text
    }
}
