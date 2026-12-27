"""Lexical reading of a shell command for the PreToolUse guard.

`commands` yields the words of every simple command in the string, looking through wrappers
(`env`, `sudo`, `nix develop -c`), `bash -c`, and `eval`. Text inside quotes, comments, and heredoc
bodies is data, not a command. Variables, command substitution inside quotes, and scripts are not
followed: this catches slips and is not a permission boundary.

Origin: written by the repository owner for another project and adapted for Kokoronome.
It is covered by this repository's LICENSE.
"""
import os
import re
import shlex

SEPARATORS = set(';&|()')
SHELLS = {'bash', 'sh', 'zsh'}
KEYWORDS = {'if', 'then', 'elif', 'else', 'while', 'until', 'do', '{', '!'}
# Wrappers that run the command after them, with the flags that take a separate value.
WRAPPERS = {
    'builtin': set(), 'command': set(), 'env': {'-u', '--unset', '-C', '--chdir'}, 'exec': {'-a'},
    'nice': {'-n'}, 'nohup': set(), 'setpriv': set(), 'sudo': {'-u', '-g', '--user', '--group'}, 'time': set(),
    'timeout': {'-k', '-s', '--kill-after', '--signal'}, 'xargs': {'-I', '-L', '-n', '-P', '-d', '-a', '-s', '-E'},
}
ASSIGNMENT = re.compile(r'\w+=')
DURATION = re.compile(r'\d+(\.\d+)?[smhd]?')
SHELL_C = re.compile(r'-[a-z]*c[a-z]*')
HEREDOC = re.compile(r'(?<!<)<<(?!<)-?\s*')
MAX_DEPTH = 4


def _scan_quotes(line, quote):
    """Mask quoted and escaped characters with NUL, and return the mask and the quote left open."""
    mask, index = list(line), 0
    while index < len(line):
        char = line[index]
        if quote == "'":
            mask[index] = '\0'
            quote = None if char == "'" else quote
        elif char == '\\' and index + 1 < len(line):
            mask[index] = mask[index + 1] = '\0'
            index += 1
        elif quote == '"':
            mask[index] = '\0'
            quote = None if char == '"' else quote
        elif char in '\'"':
            mask[index], quote = '\0', char
        elif char == '#' and (index == 0 or line[index - 1].isspace() or line[index - 1] in SEPARATORS):
            return ''.join(mask[:index]), None
        index += 1
    return ''.join(mask), quote


def _logical_lines(command):
    """Lines without comments and heredoc bodies, joined while a quote stays open."""
    pending, quote, delimiters = '', None, []
    for line in command.replace('\\\n', ' ').split('\n'):
        if delimiters and quote is None:
            if line.strip() == delimiters[0]:
                delimiters.pop(0)
            continue
        mask, quote = _scan_quotes(line, quote)
        code = line[:len(mask)]
        for match in HEREDOC.finditer(mask):
            word = re.match(r'''(['"]?)([^\s'";&|()<>]+)\1''', code[match.end():])
            if word:
                delimiters.append(word[2])
        pending += code
        if quote is None:
            yield pending
            pending = ''
        else:
            pending += '\n'
    if pending:
        yield pending


def _segments(line):
    lexer = shlex.shlex(line, posix=True, punctuation_chars=True)
    lexer.commenters = ''
    lexer.whitespace_split = True
    segment = []
    for token in lexer:
        if token and set(token) <= SEPARATORS:
            yield segment
            segment = []
        else:
            segment.append(token)
    yield segment


def _unwrap(words):
    """Split `words` into the leading environment assignments and the command they apply to."""
    assignments, index, value_flags, wrapped = [], 0, set(), False
    while index < len(words):
        word = words[index]
        if word in KEYWORDS:
            index += 1
        elif ASSIGNMENT.match(word):
            assignments.append(word)
            index += 1
        elif os.path.basename(word) in WRAPPERS:
            value_flags, wrapped = WRAPPERS[os.path.basename(word)], True
            index += 1
        elif wrapped and word in value_flags:
            index += 2
        elif wrapped and (word.startswith('-') or DURATION.fullmatch(word)):
            index += 1
        else:
            break
    return assignments, words[index:]


def commands(text, depth=0):
    """Yield `(assignments, words)` for each simple command. Raises ValueError on unbalanced quotes."""
    if depth > MAX_DEPTH:
        return
    for line in _logical_lines(text):
        for segment in _segments(line):
            assignments, words = _unwrap(segment)
            if assignments or words:
                yield assignments, words
            yield from _nested(words, depth + 1)


def _nested(words, depth):
    if not words:
        return
    head, args = os.path.basename(words[0]), words[1:]
    if head == 'eval':
        yield from commands(' '.join(args), depth)
    elif head in SHELLS:
        for index, arg in enumerate(args[:-1]):
            if SHELL_C.fullmatch(arg):
                yield from commands(args[index + 1], depth)
                return
    elif head == 'nix':
        for index, arg in enumerate(args[:-1]):
            if arg in ('-c', '--command'):
                yield from commands(shlex.join(args[index + 1:]), depth)
                return
