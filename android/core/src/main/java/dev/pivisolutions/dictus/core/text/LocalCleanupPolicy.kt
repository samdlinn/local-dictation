package dev.pivisolutions.dictus.core.text

/** Only accept punctuation and capitalization edits that preserve protected tokens. */
object LocalCleanupPolicy {
    private val spaces = Regex("\\s+")
    private val boundaries = Regex("[^\\p{L}\\p{N}']+")
    private val symbols = "@./\\_:+%\u0024#=&<>|~^*{}[]\u0060\u20ac\u00a3\u2212\u00a5"

    internal fun protectedTokens(text: String) = text.split(spaces)
        .map { it.trimEnd(',', '.', '!', '?', ';', ':') }
        .filter { token ->
            token.any { it.isDigit() || it in symbols } || ('-' in token && token != "-")
        }

    internal fun words(text: String) = text.lowercase().replace('\u2019', '\'')
        .split(boundaries).map { it.trim('\'') }.filter { it.isNotEmpty() }

    fun accept(input: String, output: String): String? {
        if ("[[END]]" in input || "[[END]]" !in output) return null
        if (output.substringAfter("[[END]]").trim() !in listOf("", "[end of text]")) return null
        val text = output.substringBefore("[[END]]").trim()
        if (text.isBlank() || text.length > input.length * 2 + 40) return null
        if (protectedTokens(input) != protectedTokens(text)) return null
        val before = words(input)
        if (before.isEmpty() || before != words(text)) return null
        return text
    }
}
