package vink.mobile.core.lifecycle

/**
 * Reads the Quint fixtures with no JSON library, so this lane needs only kotlin.test: objects
 * become `Map<String, Any?>`, arrays `List<Any?>`, integers `Long`. Fractions, exponents and
 * trailing input are refused rather than guessed, as the fixtures hold none.
 */
internal object FixtureJson {
    fun parse(text: String): Any? {
        val parser = Parser(text)
        val value = parser.value()
        parser.skipSpace()
        check(parser.at == text.length) { "trailing input at ${parser.at}" }
        return value
    }

    private class Parser(private val text: String) {
        var at = 0

        fun skipSpace() {
            while (at < text.length && text[at].isWhitespace()) at++
        }

        private fun expect(char: Char) {
            skipSpace()
            check(at < text.length && text[at] == char) { "expected '$char' at $at" }
            at++
        }

        private fun peek(): Char {
            skipSpace()
            check(at < text.length) { "unexpected end of input" }
            return text[at]
        }

        fun value(): Any? = when (val char = peek()) {
            '{' -> obj()
            '[' -> array()
            '"' -> string()
            't' -> literal("true", true)
            'f' -> literal("false", false)
            'n' -> literal("null", null)
            else -> if (char == '-' || char.isDigit()) number() else error("unexpected '$char' at $at")
        }

        private fun obj(): Map<String, Any?> {
            expect('{')
            val result = LinkedHashMap<String, Any?>()
            if (peek() == '}') {
                at++
                return result
            }
            while (true) {
                skipSpace()
                val key = string()
                expect(':')
                check(key !in result) { "duplicate key $key" }
                result[key] = value()
                if (peek() == ',') at++ else break
            }
            expect('}')
            return result
        }

        private fun array(): List<Any?> {
            expect('[')
            val result = ArrayList<Any?>()
            if (peek() == ']') {
                at++
                return result
            }
            while (true) {
                result += value()
                if (peek() == ',') at++ else break
            }
            expect(']')
            return result
        }

        private fun string(): String {
            expect('"')
            val out = StringBuilder()
            while (true) {
                check(at < text.length) { "unterminated string" }
                when (val char = text[at++]) {
                    '"' -> return out.toString()
                    '\\' -> {
                        when (val escaped = text[at++]) {
                            '"', '\\', '/' -> out.append(escaped)
                            'b' -> out.append('\b')
                            'f' -> out.append('\u000C')
                            'n' -> out.append('\n')
                            'r' -> out.append('\r')
                            't' -> out.append('\t')
                            'u' -> {
                                out.append(text.substring(at, at + 4).toInt(16).toChar())
                                at += 4
                            }
                            else -> error("bad escape '\\$escaped' at $at")
                        }
                    }
                    else -> out.append(char)
                }
            }
        }

        private fun number(): Long {
            val start = at
            if (text[at] == '-') at++
            while (at < text.length && text[at].isDigit()) at++
            check(at == text.length || text[at] !in ".eE") { "only integers are expected, at $start" }
            return text.substring(start, at).toLong()
        }

        private fun literal(word: String, value: Any?): Any? {
            check(text.startsWith(word, at)) { "expected $word at $at" }
            at += word.length
            return value
        }
    }
}
