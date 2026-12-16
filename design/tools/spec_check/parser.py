"""A throwaway parser for the grammar in `spec/09-grammar.md`.

It exists to test the specification until the real parser can do so, and is then deleted
(milestone M1). It favors brevity over error messages and must not become the real parser.
"""
import re, sys
KW = set('module import pub type opaque unboxed trait impl effect fn let mut extern test deriving match if else for while in break continue return defer handle resume with local unique once true false self Self'.split())
PRIM = set('i8 i16 i32 i64 u8 u16 u32 u64 usize f32 f64'.split())
OPS = ['..=', '|>', '->', '=>', '==', '!=', '<=', '>=', '&&', '||', '..', '+', '-', '*', '/', '%', '<', '>', '=', '!', '|', '?', '@', '.', ',', ':', ';', '(', ')', '[', ']', '{', '}']
CONT = set('|> . + * / % && == != < <= > >= .. ..= else with deriving'.split())

class SyntaxProblem(Exception):
    pass

class Token:

    def __init__(s, k, v, nl, adj, pos):
        s.k, s.v, s.nl, s.adj, s.pos = (k, v, nl, adj, pos)

    def __repr__(s):
        return f'{s.k}:{s.v!r}@{s.pos}'

def lex(src):
    i = 0
    out = []
    nl = False
    last = -1

    def string(i):
        tri = src.startswith('"""', i)
        i += 3 if tri else 1
        parts = []
        cur = ''
        while True:
            if i >= len(src):
                raise SyntaxProblem('unterminated string')
            if src.startswith('"""' if tri else '"', i):
                return (parts + [cur], i + (3 if tri else 1))
            if tri and src.startswith('$${', i):
                cur += '${'
                i += 3
                continue
            if src.startswith('${', i):
                d = 1
                j = i + 2
                while d:
                    if j >= len(src):
                        raise SyntaxProblem('unterminated ${')
                    if src[j] == '"':
                        _, j = string(j)
                        continue
                    d += (src[j] == '{') - (src[j] == '}')
                    j += 1
                parts += [cur, Parser(lex(src[i + 2:j - 1])).only_expr()]
                cur = ''
                i = j
                continue
            if src[i] == '\\' and (not tri):
                cur += src[i:i + 2]
                i += 2
                continue
            if src[i] == '\n' and (not tri):
                raise SyntaxProblem('newline in string')
            cur += src[i]
            i += 1
    while i < len(src):
        c = src[i]
        if c == '\n':
            nl = True
            i += 1
            continue
        if c in ' \t\r':
            i += 1
            continue
        if src.startswith('//', i):
            while i < len(src) and src[i] != '\n':
                i += 1
            continue
        if c == '"':
            v, j = string(i)
            k = 'str'
        elif (m := re.compile("'(\\\\u\\{[0-9a-fA-F]+\\}|\\\\.|[^'\\\\])'").match(src, i)):
            k, v, j = ('lit', m.group(), m.end())
        elif c.isdigit():
            afterdot = out and out[-1].v == '.' and (last == i)
            m = re.compile('\\d+' if afterdot else '0x[0-9A-Fa-f_]+|0o[0-7_]+|0b[01_]+|\\d[\\d_]*(\\.\\d[\\d_]*)?([eE][+-]?\\d+)?([iuf]\\d+|usize)?').match(src, i)
            k, v, j = ('num', m.group(), m.end())
        elif c.isalpha() or c == '_':
            m = re.compile('\\w+').match(src, i)
            v = m.group()
            j = m.end()
            k = 'kw' if v in KW else 'wild' if v == '_' else 'Up' if v[0].isupper() else 'lo'
        else:
            for o in OPS:
                if src.startswith(o, i):
                    k, v, j = ('op', o, i + len(o))
                    break
            else:
                raise SyntaxProblem(f'bad char {c!r}')
        out.append(Token(k, v, nl, last == i, i))
        nl = False
        last = j
        i = j
    out.append(Token('eof', '', True, False, len(src)))
    return out

class Parser:

    def __init__(s, t):
        s.t = t
        s.i = 0
        s.paren = False
        s.hdr = False
        s.stage = False

    @property
    def c(s):
        return s.t[s.i]

    def la(s, n=1):
        return s.t[min(s.i + n, len(s.t) - 1)]

    def adv(s):
        s.i += 1
        return s.t[s.i - 1]

    def at(s, *v):
        return s.c.v in v and s.c.k in ('op', 'kw')

    def word(s, w):
        return s.c.k == 'lo' and s.c.v == w

    def eat(s, v):
        if s.at(v):
            return s.adv()

    def exp(s, v):
        if not s.at(v):
            raise SyntaxProblem(f'expected {v!r}, got {s.c}')
        return s.adv()

    def kind(s, *k):
        if s.c.k not in k:
            raise SyntaxProblem(f'expected {k}, got {s.c}')
        return s.adv().v

    def cont(s):
        return s.paren or not s.c.nl or s.c.v in CONT

    def inside(s, f, paren, hdr=False):
        o = (s.paren, s.hdr, s.stage)
        s.paren, s.hdr, s.stage = (paren, hdr, False)
        try:
            return f()
        finally:
            s.paren, s.hdr, s.stage = o

    def lst(s, close, f):
        r = []
        while not s.at(close):
            r.append(f())
            if not s.eat(','):
                break
        s.exp(close)
        return r

    def group(s, o, c, f):
        s.exp(o)
        return s.inside(lambda: s.lst(c, f), True)

    def only_expr(s):
        e = s.expr()
        if s.c.k != 'eof':
            raise SyntaxProblem(f'trailing {s.c}')
        return e

    def file(s):
        r = []
        while s.at('import'):
            r.append(s.imp())
            s.sep('eof')
        while s.c.k != 'eof':
            r.append(s.decl())
            s.sep('eof')
        return r

    def sep(s, close):
        if s.at(close) or s.c.k == 'eof' or s.eat(';') or s.c.nl:
            return
        raise SyntaxProblem(f'expected end of statement, got {s.c}')

    def imp(s):
        s.adv()
        p = [s.kind('lo')]
        while s.eat('/'):
            p.append(s.kind('lo'))
        if s.eat('.'):
            return ('import', p, s.group('{', '}', lambda: s.kind('lo', 'Up')))
        if s.word('as'):
            s.adv()
            return ('import', p, s.kind('lo'))
        return ('import', p)

    def isdecl(s):
        return s.at('pub', 'fn', 'type', 'opaque', 'unboxed', 'trait', 'impl', 'effect', 'extern', 'import', 'test')

    def decl(s):
        if s.eat('pub'):
            if s.eat('('):
                if not s.word('pkg'):
                    raise SyntaxProblem('pkg')
                s.adv()
                s.exp(')')
            if s.at('impl', 'extern', 'test'):
                raise SyntaxProblem('pub not allowed')
        if s.at('fn'):
            g = s.sig()
            return ('fn', g, s.block())
        if s.at('opaque', 'unboxed', 'type'):
            return s.typedecl()
        if s.eat('trait'):
            n = s.kind('Up')
            s.bounds() if s.eat(':') else None
            return ('trait', n, s.traitbody(False))
        if s.eat('effect'):
            n = s.kind('Up')
            if s.eat('='):
                return ('effalias', n, s.row())
            s.generics()
            b = s.sigs()
            s.eat('deriving') and s.group('(', ')', s.tname)
            return ('effect', n, b)
        if s.eat('let'):
            n = s.kind('lo')
            s.exp(':')
            t = s.type()
            s.exp('=')
            return ('const', n, t, s.expr())
        if s.eat('impl'):
            s.generics()
            n = s.tname()
            s.exp('for')
            t = s.type()
            return ('impl', n, t, s.traitbody(True))
        if s.eat('test'):
            s.kind('str')
            return ('test', s.block())
        if s.eat('extern'):
            s.kind('str')
            if s.word('from'):
                s.adv()
                s.kind('str')
            return ('extern', s.sigs())
        raise SyntaxProblem(f'expected declaration, got {s.c}')

    def sigs(s):
        s.exp('{')
        r = []
        while not s.at('}'):
            r.append(s.sig())
            if not s.eat(','):
                s.sep('}')
        s.exp('}')
        return r

    def sig(s):
        s.exp('fn')
        n = s.kind('lo')
        s.generics()
        p = s.group('(', ')', s.param)
        s.exp('->')
        t = s.type()
        e = s.oprow()
        return (n, p, t, e)

    def oprow(s):
        return s.row() if s.eat('/') else None

    def param(s):
        if s.at('local', 'unique', 'once') and s.la().v == 'self':
            s.adv()
        if s.eat('self'):
            return 'self'
        s.eat('mut')
        n = s.kind('lo')
        s.exp(':')
        return (n, s.type())

    def generics(s):
        if s.at('['):
            return s.group('[', ']', s.gen)

    def gen(s):
        s.eat('once')
        n = s.kind('Up')
        if s.eat(':'):
            s.bounds()
        return n

    def bounds(s):
        while True:
            s.tname()
            if s.at('['):
                s.group('[', ']', lambda: (s.kind('Up'), s.exp('='), s.type()))
            if not s.eat('+'):
                break

    def traitbody(s, imp):
        s.exp('{')
        r = []
        while not s.at('}'):
            if s.eat('type'):
                r.append(s.kind('Up'))
                if imp:
                    s.exp('=')
                    s.type()
            else:
                g = s.sig()
                r.append((g, s.block() if imp or s.at('{') else None))
            if not s.eat(','):
                s.sep('}')
        s.exp('}')
        return r

    def fields(s):
        return s.group('{', '}', lambda: (s.kind('lo'), s.exp(':'), s.type())[::2])

    def typedecl(s):
        s.eat('opaque')
        s.eat('unboxed')
        s.exp('type')
        n = s.kind('Up')
        s.generics()
        s.exp('=')
        if s.at('|'):
            b = []
            while s.eat('|'):
                v = s.kind('Up')
                b.append((v, s.group('(', ')', s.type) if s.at('(') and (not s.c.nl) else s.fields() if s.at('{') and (not s.c.nl) else None))
            b = ('sum', b)
        elif s.at('{'):
            b = ('rec', s.fields())
        else:
            b = ('alias', s.type())
        if s.eat('deriving'):
            s.group('(', ')', lambda: (s.tname(), s.group('(', ')', lambda: s.kind('lo')) if s.at('(') else None))
        return ('type', n, b)

    def tname(s):
        p = []
        while s.c.k == 'lo' and s.la().v == '.':
            p.append(s.adv().v)
            s.adv()
        if s.c.k == 'Up' or s.at('Self') or s.c.v in PRIM:
            q = s.c
            p.append(s.adv().v)
            if not p[:-1] and (q.k == 'Up' or q.v == 'Self') and s.at('.') and (s.la().k == 'Up'):
                s.adv()
                p.append(s.adv().v)
            return '.'.join(p)
        raise SyntaxProblem(f'expected type name, got {s.c}')

    def type(s):
        m = []
        while s.at('local', 'unique', 'once'):
            m.append(s.adv().v)
        if s.at('('):
            b = ('tup', s.group('(', ')', s.type))
        elif s.eat('fn'):
            a = s.group('(', ')', s.type)
            s.exp('->')
            r = s.type()
            b = ('fnT', a, r, s.oprow())
        else:
            b = s.tname()
            if s.at('['):
                b = (b, s.group('[', ']', s.targ))
        return (tuple(m), b) if m else b

    def targ(s):
        return s.row() if s.at('{') else s.type()

    def row(s):
        if s.c.k == 'Up':
            return s.adv().v
        s.exp('{')

        def f():
            r = []
            v = None
            while not s.at('}', '|'):
                n = s.tname()
                r.append((n, s.group('[', ']', s.targ)) if s.at('[') else n)
                if not s.eat(','):
                    break
            if s.eat('|'):
                v = s.kind('Up')
            s.exp('}')
            return (r, v)
        return s.inside(f, True)

    def block(s):
        s.exp('{')
        return s.inside(lambda: ('block', s.stmts('}')), False)

    def stmts(s, close):
        r = []
        while not s.at(close) and s.c.k != 'eof':
            r.append(s.stmt())
            s.sep(close)
        if close != 'eof':
            s.exp(close)
        return r

    def stmt(s):
        if s.eat('let'):
            if s.eat('mut'):
                p = ('mut', s.kind('lo'))
            else:
                p = s.pat()
            t = s.type() if s.eat(':') else None
            s.exp('=')
            return ('let', p, t, s.expr())
        if s.eat('defer'):
            return ('defer', s.expr())
        if getattr(s, 'frag', 0) and s.isdecl():
            return s.decl() if not s.at('import') else s.imp()
        return s.body()

    def body(s):
        e = s.expr()
        if s.at('=') and (not s.c.nl):
            x = e
            while x[0] in ('.', 'idx'):
                x = x[1]
            if x[0] != 'var' or not x[1][0].islower():
                raise SyntaxProblem('not assignable')
            s.adv()
            return ('set', e, s.expr())
        return e

    def expr(s):
        if s.at('||', '|'):
            return s.closure()
        if s.eat('return'):
            return ('return', None if s.c.nl and (not s.paren) or s.at('}', ')', ']', ',', ';') or s.c.k == 'eof' else s.expr())
        if s.at('break', 'continue'):
            return (s.adv().v,)
        return s.pipe()

    def closure(s):
        ps = []
        if not s.eat('||'):
            s.exp('|')
            ps = s.lst('|', lambda: (s.atom(), s.type() if s.eat(':') else None))
        if s.eat('->'):
            t = s.type()
            s.oprow()
            return ('lam', ps, s.block())
        return ('lam', ps, s.body())

    def pipe(s):
        l = s.binl(0)
        while s.at('|>') and s.cont():
            s.adv()
            p = [s.name()]
            while s.at('.'):
                s.adv()
                p.append(s.name())
            a = []
            if s.at('(') and (not (s.c.nl and (not s.paren))):
                a = s.args(True)
            l = ('|>', l, '.'.join(p), a)
            while s.at('?') and (not s.c.nl):
                s.adv()
                l = ('?', l)
        return l
    LV = [(['||'], 1), (['&&'], 1), ('== != < <= > >='.split(), 0), (['..', '..='], 0), (['+', '-'], 1), (['*', '/', '%'], 1)]

    def binl(s, n):
        if n == len(s.LV):
            return s.unary()
        ops, many = s.LV[n]
        l = s.binl(n + 1)
        while s.at(*ops) and s.cont():
            o = s.adv().v
            l = (o, l, s.binl(n + 1))
            if not many:
                if s.at(*ops) and s.cont():
                    raise SyntaxProblem(f'{s.c.v} does not chain')
                break
        return l

    def unary(s):
        if s.at('-', '!'):
            o = s.adv().v
            return ('u' + o, s.unary())
        return s.postfix()

    def name(s):
        return s.kind('lo', 'Up')

    def args(s, stage=False):

        def a():
            if s.c.k == 'lo' and s.la().v == ':':
                n = s.adv().v
                s.adv()
                if s.at(',', ')'):
                    return (n + ':', ('var', n))
                if stage and s.c.k == 'wild':
                    s.adv()
                    return (n + ':', '_')
                return (n + ':', s.expr())
            if stage and s.c.k == 'wild':
                s.adv()
                return '_'
            return s.expr()
        return s.group('(', ')', a)

    def postfix(s):
        e = s.primary()
        while True:
            fresh = s.c.nl and (not s.paren)
            if s.at('.'):
                s.adv()
                e = ('.', e, s.adv().v if s.c.k in ('num', 'Up', 'lo') else s.name())
            elif fresh:
                return e
            elif s.at('('):
                e = ('call', e, s.args())
            elif s.at('['):
                s.adv()
                x = s.inside(s.expr, True)
                s.exp(']')
                e = ('idx', e, x)
            elif s.at('?'):
                s.adv()
                e = ('?', e)
            elif s.at('{') and (not s.hdr) and s.typath(e):
                e = ('new', e, s.recf(True))
            else:
                return e

    def typath(s, e):
        return e[0] == 'var' and e[1][0].isupper() or (e[0] == '.' and isinstance(e[2], str) and e[2][0].isupper())

    def recf(s, pun):

        def f():
            n = s.kind('lo')
            if s.eat(':'):
                return (n, s.expr())
            if pun:
                return (n, ('var', n))
            raise SyntaxProblem('field needs value')
        return s.group('{', '}', f)

    def header(s):
        o = s.hdr
        s.hdr = True
        try:
            return s.expr()
        finally:
            s.hdr = o

    def primary(s):
        k = s.c.k
        if k == 'num' or k == 'lit':
            return ('lit', s.adv().v)
        if k == 'str':
            return ('str', s.adv().v)
        if s.at('true', 'false'):
            return ('lit', s.adv().v)
        if k == 'lo' and s.la().k == 'str' and s.la().adj:
            n = s.adv().v
            return ('tag', n, s.adv().v)
        if k in ('lo', 'Up'):
            return ('var', s.adv().v)
        if s.at('self', 'resume'):
            return ('var', s.adv().v)
        if s.at('?'):
            s.adv()
            return ('hole', s.adv().v if s.c.k == 'lo' and s.c.adj else None)
        if s.at('('):
            n = s.t[s.i]
            es = s.group('(', ')', s.expr)
            return es[0] if len(es) == 1 else ('tuple', es)
        if s.at('['):
            return ('arr', s.group('[', ']', s.expr))
        if s.at('{'):
            return s.brace()
        if s.eat('if'):
            return s.if_()
        if s.eat('match'):
            e = s.header()
            return ('match', e, s.arms(lambda: (s.pat(), s.inside(s.expr, s.paren) if s.eat('if') else None, s.exp('=>'), s.body())))
        if s.eat('handle'):
            e = s.header()
            return ('handle', e, s.arms(s.clause))
        if s.eat('for'):
            p = s.pat()
            s.exp('in')
            e = s.header()
            return ('for', p, e, s.block())
        if s.eat('while'):
            if s.eat('let'):
                p = s.pat()
                s.exp('=')
                e = s.header()
                return ('whilelet', p, e, s.block())
            e = s.header()
            return ('while', e, s.block())
        raise SyntaxProblem(f'expected expression, got {s.c}')

    def if_(s):
        if s.eat('let'):
            p = s.pat()
            s.exp('=')
            c = ('let', p, s.header())
        else:
            c = s.header()
        a = s.block()
        b = None
        if s.eat('else'):
            b = s.if_() if s.eat('if') else s.block()
        return ('if', c, a, b)

    def arms(s, f):
        s.exp('{')

        def g():
            r = []
            while not s.at('}'):
                r.append(f())
                if not s.eat(','):
                    s.sep('}')
            s.exp('}')
            return r
        return s.inside(g, False)

    def clause(s):
        if s.eat('return'):
            p = s.pat()
            s.exp('=>')
            return ('ret', p, s.body())
        n = s.tname()
        g = s.group('[', ']', s.type) if s.at('[') else None
        s.exp('.')
        o = s.kind('lo')
        a = s.group('(', ')', s.pat)
        s.exp('=>')
        return (n + '.' + o, a, s.body())

    def brace(s):
        s.exp('{')

        def f():
            if s.at('}'):
                s.adv()
                return ('block', [])
            x = s.stmt()
            if s.at('with'):
                if x[0] in ('let', 'defer', 'set'):
                    raise SyntaxProblem('with')
                s.adv()
                s.paren = True
                r = s.lst('}', lambda: (s.kind('lo'), s.exp(':'), s.expr())[::2])
                return ('upd', x, r)
            s.sep('}')
            return ('block', [x] + s.stmts('}'))
        return s.inside(f, False)

    def pat(s):
        s.eat('|')
        r = [s.atom()]
        while s.eat('|'):
            r.append(s.atom())
        return r[0] if len(r) == 1 else ('or', r)

    def atom(s):
        k = s.c.k
        if k == 'wild':
            s.adv()
            return '_'
        if s.at('-'):
            s.adv()
            return ('lit', '-' + s.kind('num'))
        if k in ('num', 'lit') or s.at('true', 'false'):
            return ('lit', s.adv().v)
        if k == 'str':
            v = s.adv().v
            if len(v) > 1:
                raise SyntaxProblem('interpolation in pattern')
            return ('lit', v[0])
        if k == 'lo' and s.la().v != '.':
            n = s.adv().v
            return ('@', n, s.atom()) if s.eat('@') else ('bind', n)
        if s.at('('):
            return ('tup', s.group('(', ')', s.pat))
        if s.at('{'):
            return ('rec', None, s.fpats())
        n = s.tname()
        if s.at('('):
            return ('con', n, s.group('(', ')', s.pat))
        if s.at('{'):
            return ('rec', n, s.fpats())
        return ('con', n, [])

    def fpats(s):
        done = [0]

        def f():
            if done[0]:
                raise SyntaxProblem("'..' must be last")
            if s.eat('..'):
                done[0] = 1
                return '..'
            n = s.kind('lo')
            return (n, s.pat() if s.eat(':') else ('bind', n))
        return s.group('{', '}', f)

def frag(src):
    p = Parser(lex(src))
    p.frag = 1
    return p.stmts('eof')

def file(src):
    return Parser(lex(src)).file()

def ex(src):
    return Parser(lex(src)).only_expr()
