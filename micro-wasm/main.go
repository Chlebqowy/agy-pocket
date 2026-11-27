//go:build js && wasm

// Orbit micro engine: micro's syntax highlighter (pkg/highlight, verbatim from
// github.com/zyedidia/micro v2.0.15, MIT) plus all of micro's built-in syntax
// files, exposed to JavaScript as the global `OrbitMicro`.
//
// The document model is a plain line buffer that implements
// highlight.LineStates, so edits re-highlight incrementally the same way the
// real micro buffer does (ReHighlightStates from the first changed line).
package main

import (
	"encoding/json"
	"regexp"
	"sort"
	"strings"
	"syscall/js"
	"time"
	"unicode/utf8"

	"orbit/micro-wasm/pkg/highlight"
	"orbit/micro-wasm/runtime"
)

const engineVersion = "micro 2.0.15-wasm"

// ---------------------------------------------------------------- syntax registry

type syntaxEntry struct {
	header *highlight.Header
	data   []byte
	file   *highlight.File // parsed lazily
}

var (
	syntaxes   []*syntaxEntry
	byFiletype = map[string]*syntaxEntry{}
)

func loadSyntaxes() {
	entries, err := runtime.SyntaxFS.ReadDir("syntax")
	if err != nil {
		return
	}
	for _, e := range entries {
		if e.IsDir() || !strings.HasSuffix(e.Name(), ".yaml") {
			continue
		}
		data, err := runtime.SyntaxFS.ReadFile("syntax/" + e.Name())
		if err != nil {
			continue
		}
		h, err := highlight.MakeHeaderYaml(data)
		if err != nil || h.FileType == "" {
			continue
		}
		s := &syntaxEntry{header: h, data: data}
		syntaxes = append(syntaxes, s)
		byFiletype[h.FileType] = s
	}
	sort.Slice(syntaxes, func(i, j int) bool { return syntaxes[i].header.FileType < syntaxes[j].header.FileType })
}

func (s *syntaxEntry) parsed() *highlight.File {
	if s.file == nil {
		f, err := highlight.ParseFile(s.data)
		if err != nil {
			return nil
		}
		s.file = f
	}
	return s.file
}

// detect follows micro's Buffer.UpdateRules order: filename match, else header
// (first line) match; ambiguity is resolved with file signatures.
func detect(path string, lines [][]byte) *syntaxEntry {
	var first []byte
	if len(lines) > 0 {
		first = lines[0]
	}
	var fname, header []*syntaxEntry
	for _, s := range syntaxes {
		if s.header.FileType == "default" {
			continue
		}
		if path != "" && s.header.MatchFileName(path) {
			fname = append(fname, s)
		} else if len(first) > 0 && s.header.MatchFileHeader(first) {
			header = append(header, s)
		}
	}
	matches := fname
	if len(matches) == 0 {
		matches = header
	}
	if len(matches) == 0 {
		return nil
	}
	if len(matches) > 1 {
		limit := len(lines)
		if limit > 100 {
			limit = 100
		}
		for _, m := range matches {
			if !m.header.HasFileSignature() {
				continue
			}
			for i := 0; i < limit; i++ {
				if m.header.MatchFileSignature(lines[i]) {
					return m
				}
			}
		}
	}
	return matches[0]
}

func buildDef(s *syntaxEntry) *highlight.Def {
	if s == nil {
		return nil
	}
	f := s.parsed()
	if f == nil {
		return nil
	}
	def, err := highlight.ParseDef(f, s.header)
	if err != nil {
		return nil
	}
	if highlight.HasIncludes(def) {
		var files []*highlight.File
		for _, inc := range highlight.GetIncludes(def) {
			if is, ok := byFiletype[inc]; ok {
				if pf := is.parsed(); pf != nil {
					files = append(files, pf)
				}
			}
		}
		highlight.ResolveIncludes(def, files)
	}
	return def
}

// ---------------------------------------------------------------- document

type edit struct {
	at       int // byte offset
	removed  string
	inserted string
	when     time.Time
}

type doc struct {
	path     string
	text     string
	lines    [][]byte
	states   []highlight.State
	matches  []highlight.LineMatch
	ft       string
	hl       *highlight.Highlighter
	undo     []edit
	redo     []edit
	savedLen int // len(undo) at last save; -1 if unreachable
}

func (d *doc) LineBytes(n int) []byte {
	if n < 0 || n >= len(d.lines) {
		return nil
	}
	return d.lines[n]
}
func (d *doc) LinesNum() int { return len(d.lines) }
func (d *doc) State(n int) highlight.State {
	if n < 0 || n >= len(d.states) {
		return nil
	}
	return d.states[n]
}
func (d *doc) SetState(n int, s highlight.State) {
	if n >= 0 && n < len(d.states) {
		d.states[n] = s
	}
}
func (d *doc) SetMatch(n int, m highlight.LineMatch) {
	if n >= 0 && n < len(d.matches) {
		d.matches[n] = m
	}
}
func (d *doc) Lock()   {}
func (d *doc) Unlock() {}

func splitLines(s string) [][]byte {
	parts := strings.Split(s, "\n")
	out := make([][]byte, len(parts))
	for i, p := range parts {
		out[i] = []byte(strings.TrimSuffix(p, "\r"))
	}
	return out
}

var cur = newDoc("", "")

func newDoc(path, text string) *doc {
	d := &doc{path: path, text: text, lines: splitLines(text)}
	d.states = make([]highlight.State, len(d.lines))
	d.matches = make([]highlight.LineMatch, len(d.lines))
	d.setSyntax(detect(path, d.lines))
	return d
}

func (d *doc) setSyntax(s *syntaxEntry) {
	d.hl = nil
	d.ft = "unknown"
	if s != nil {
		if def := buildDef(s); def != nil {
			d.hl = highlight.NewHighlighter(def)
			d.ft = s.header.FileType
		}
	}
	for i := range d.states {
		d.states[i] = nil
		d.matches[i] = nil
	}
	if d.hl != nil {
		d.hl.HighlightStates(d)
	}
}

func lineOf(s string, off int) int { return strings.Count(s[:off], "\n") }

// apply replaces text[at:at+len(removed)] with inserted, then re-highlights
// incrementally from the first changed line.
func (d *doc) apply(at int, removed, inserted string) {
	old := d.text
	startLine := lineOf(old, at)
	oldEndLine := lineOf(old, at+len(removed))
	d.text = old[:at] + inserted + old[at+len(removed):]
	newEndLine := lineOf(d.text, at+len(inserted))
	d.lines = splitLines(d.text)
	n := len(d.lines)

	states := make([]highlight.State, n)
	copy(states, d.states[:min(startLine, len(d.states))])
	tailOld := oldEndLine + 1
	for i := newEndLine + 1; i < n && tailOld < len(d.states); i, tailOld = i+1, tailOld+1 {
		states[i] = d.states[tailOld]
	}
	d.states = states
	d.matches = make([]highlight.LineMatch, n)
	if d.hl != nil {
		// Changed lines start out nil, which can equal a real state, so keep
		// going until the rehighlight has passed the last changed line.
		for i := startLine; i < n; {
			end := d.hl.ReHighlightStates(d, i)
			if end >= newEndLine {
				break
			}
			i = end + 1
		}
	}
}

func (d *doc) modified() bool { return d.savedLen != len(d.undo) }

// ---------------------------------------------------------------- DTOs

type stateDTO struct {
	Filetype      string `json:"filetype"`
	LineCount     int    `json:"lineCount"`
	Dirty         bool   `json:"dirty"`
	CanUndo       bool   `json:"canUndo"`
	CanRedo       bool   `json:"canRedo"`
	EngineVersion string `json:"engineVersion"`
	FiletypeCount int    `json:"filetypeCount"`
}

type tokenDTO struct {
	Text  string `json:"text"`
	Group string `json:"group"`
}

type lineTokensDTO struct {
	Line   int        `json:"line"`
	Tokens []tokenDTO `json:"tokens"`
}

type undoRedoDTO struct {
	Changed bool     `json:"changed"`
	Content string   `json:"content"`
	Offset  int      `json:"offset"`
	State   stateDTO `json:"state"`
}

type findDTO struct {
	Found        bool   `json:"found"`
	StartLine    int    `json:"startLine"`
	StartCol     int    `json:"startCol"`
	EndLine      int    `json:"endLine"`
	EndCol       int    `json:"endCol"`
	TotalMatches int    `json:"totalMatches"`
	MatchIndex   int    `json:"matchIndex"`
	Error        string `json:"error,omitempty"`
}

type bracketDTO struct {
	Matched   bool   `json:"matched"`
	Line      int    `json:"line"`
	Col       int    `json:"col"`
	MatchLine int    `json:"matchLine"`
	MatchCol  int    `json:"matchCol"`
	Char      string `json:"char,omitempty"`
}

func mustJSON(v any) string {
	b, err := json.Marshal(v)
	if err != nil {
		return "{}"
	}
	return string(b)
}

func stateOf(d *doc) stateDTO {
	return stateDTO{
		Filetype:      d.ft,
		LineCount:     len(d.lines),
		Dirty:         d.modified(),
		CanUndo:       len(d.undo) > 0,
		CanRedo:       len(d.redo) > 0,
		EngineVersion: engineVersion,
		FiletypeCount: len(syntaxes),
	}
}

func argStr(args []js.Value, i int) string {
	if i < len(args) && args[i].Type() == js.TypeString {
		return args[i].String()
	}
	return ""
}

func argInt(args []js.Value, i, def int) int {
	if i < len(args) && args[i].Type() == js.TypeNumber {
		return args[i].Int()
	}
	return def
}

func argBool(args []js.Value, i int, def bool) bool {
	if i < len(args) && args[i].Type() == js.TypeBoolean {
		return args[i].Bool()
	}
	return def
}

// line/rune-column <-> byte offset in d.text
func (d *doc) offset(line, col int) int {
	off := 0
	for i := 0; i < line && i < len(d.lines); i++ {
		off = strings.IndexByte(d.text[off:], '\n') + off + 1
	}
	rest := d.text[off:]
	if nl := strings.IndexByte(rest, '\n'); nl >= 0 {
		rest = rest[:nl]
	}
	for col > 0 && len(rest) > 0 {
		_, sz := utf8.DecodeRuneInString(rest)
		off += sz
		rest = rest[sz:]
		col--
	}
	return off
}

func (d *doc) loc(off int) (int, int) {
	prefix := d.text[:off]
	line := strings.Count(prefix, "\n")
	lineStart := strings.LastIndexByte(prefix, '\n') + 1
	return line, utf8.RuneCountInString(prefix[lineStart:])
}

// ---------------------------------------------------------------- JS API

func jsOpen(_ js.Value, args []js.Value) any {
	cur = newDoc(argStr(args, 0), argStr(args, 1))
	return mustJSON(stateOf(cur))
}

func jsSetFiletype(_ js.Value, args []js.Value) any {
	ft := argStr(args, 0)
	if ft == "" || ft == "unknown" {
		cur.setSyntax(detect(cur.path, cur.lines))
	} else {
		cur.setSyntax(byFiletype[ft])
	}
	return mustJSON(stateOf(cur))
}

func jsDetectFiletype(_ js.Value, args []js.Value) any {
	s := detect(argStr(args, 0), [][]byte{[]byte(argStr(args, 1))})
	if s == nil {
		return "unknown"
	}
	return s.header.FileType
}

func jsGetState(_ js.Value, _ []js.Value) any { return mustJSON(stateOf(cur)) }
func jsGetContent(_ js.Value, _ []js.Value) any { return cur.text }

func (d *doc) record(at int, removed, inserted string) {
	now := time.Now()
	// Coalesce runs of typing (pure inserts continuing the previous insert, or
	// backspaces continuing the previous delete) like micro's undo groups.
	if n := len(d.undo); n > 0 && len(d.redo) == 0 && d.savedLen != n {
		last := &d.undo[n-1]
		quick := now.Sub(last.when) < 900*time.Millisecond
		if quick && removed == "" && last.removed == "" && at == last.at+len(last.inserted) && !strings.Contains(inserted, "\n") {
			last.inserted += inserted
			last.when = now
			return
		}
		if quick && inserted == "" && last.inserted == "" && at+len(removed) == last.at && !strings.Contains(removed, "\n") {
			last.at = at
			last.removed = removed + last.removed
			last.when = now
			return
		}
	}
	d.undo = append(d.undo, edit{at: at, removed: removed, inserted: inserted, when: now})
	if d.savedLen > len(d.undo)-1 {
		d.savedLen = -1
	}
	d.redo = d.redo[:0]
}

func jsApplyEdit(_ js.Value, args []js.Value) any {
	next := argStr(args, 0)
	old := cur.text
	if next == old {
		return mustJSON(stateOf(cur))
	}
	p := 0
	for p < len(old) && p < len(next) && old[p] == next[p] {
		p++
	}
	for p > 0 && p < len(old) && !utf8.RuneStart(old[p]) {
		p--
	}
	eo, en := len(old), len(next)
	for eo > p && en > p && old[eo-1] == next[en-1] {
		eo--
		en--
	}
	for eo < len(old) && !utf8.RuneStart(old[eo]) {
		eo++
		en++
	}
	removed, inserted := old[p:eo], next[p:en]
	cur.record(p, removed, inserted)
	cur.apply(p, removed, inserted)
	return mustJSON(stateOf(cur))
}

func jsReplaceRange(_ js.Value, args []js.Value) any {
	a := cur.offset(argInt(args, 0, 0), argInt(args, 1, 0))
	b := cur.offset(argInt(args, 2, 0), argInt(args, 3, 0))
	if b < a {
		a, b = b, a
	}
	text := argStr(args, 4)
	removed := cur.text[a:b]
	if removed == text {
		return mustJSON(stateOf(cur))
	}
	cur.record(a, removed, text)
	cur.apply(a, removed, text)
	return mustJSON(stateOf(cur))
}

func jsUndo(_ js.Value, _ []js.Value) any {
	n := len(cur.undo)
	if n == 0 {
		return mustJSON(undoRedoDTO{Content: cur.text, Offset: -1, State: stateOf(cur)})
	}
	e := cur.undo[n-1]
	cur.undo = cur.undo[:n-1]
	cur.redo = append(cur.redo, e)
	cur.apply(e.at, e.inserted, e.removed)
	return mustJSON(undoRedoDTO{Changed: true, Content: cur.text, Offset: e.at + len(e.removed), State: stateOf(cur)})
}

func jsRedo(_ js.Value, _ []js.Value) any {
	n := len(cur.redo)
	if n == 0 {
		return mustJSON(undoRedoDTO{Content: cur.text, Offset: -1, State: stateOf(cur)})
	}
	e := cur.redo[n-1]
	cur.redo = cur.redo[:n-1]
	cur.undo = append(cur.undo, e)
	cur.apply(e.at, e.removed, e.inserted)
	return mustJSON(undoRedoDTO{Changed: true, Content: cur.text, Offset: e.at + len(e.inserted), State: stateOf(cur)})
}

func jsMarkSaved(_ js.Value, _ []js.Value) any {
	cur.savedLen = len(cur.undo)
	return mustJSON(stateOf(cur))
}

var groupNames map[highlight.Group]string

func groupName(g highlight.Group) string {
	if groupNames == nil || len(groupNames) <= len(highlight.Groups) {
		groupNames = map[highlight.Group]string{0: "default"}
		for name, id := range highlight.Groups {
			if name != "" {
				groupNames[id] = name
			}
		}
	}
	if n, ok := groupNames[g]; ok {
		return n
	}
	return "default"
}

func jsTokenize(_ js.Value, args []js.Value) any {
	total := len(cur.lines)
	start := max(0, min(argInt(args, 0, 0), total))
	end := min(total, start+argInt(args, 1, total))
	out := tokenizeDoc(cur, start, end)
	// Drop match maps outside the requested window to keep memory flat (micro does the same).
	for i := range cur.matches {
		if i < start || i >= end {
			cur.matches[i] = nil
		}
	}
	return mustJSON(out)
}

// tokenizeDoc highlights lines [start, end) of d into runs of (text, group).
func tokenizeDoc(d *doc, start, end int) []lineTokensDTO {
	if d.hl != nil && end > start {
		d.hl.HighlightMatches(d, start, end-1)
	}
	out := make([]lineTokensDTO, 0, end-start)
	for ln := start; ln < end; ln++ {
		lb := d.lines[ln]
		m := d.matches[ln]
		if len(lb) == 0 {
			out = append(out, lineTokensDTO{Line: ln, Tokens: []tokenDTO{}})
			continue
		}
		if len(m) == 0 {
			out = append(out, lineTokensDTO{Line: ln, Tokens: []tokenDTO{{Text: string(lb), Group: "default"}}})
			continue
		}
		pos := make([]int, 0, len(m))
		for p := range m {
			pos = append(pos, p)
		}
		sort.Ints(pos)
		runes := []rune(string(lb))
		toks := make([]tokenDTO, 0, len(pos)+1)
		at, group := 0, "default"
		for _, p := range pos {
			p = max(0, min(p, len(runes)))
			if p > at {
				toks = append(toks, tokenDTO{Text: string(runes[at:p]), Group: group})
				at = p
			}
			group = groupName(m[p])
		}
		if at < len(runes) {
			toks = append(toks, tokenDTO{Text: string(runes[at:]), Group: group})
		}
		out = append(out, lineTokensDTO{Line: ln, Tokens: toks})
	}
	return out
}

// Markdown fence names that aren't micro filetype names
var langAliases = map[string]string{
	"js": "javascript", "jsx": "javascript", "mjs": "javascript", "cjs": "javascript",
	"ts": "typescript", "tsx": "typescript", "py": "python", "python3": "python",
	"sh": "shell", "bash": "shell", "zsh": "shell", "console": "shell", "shellsession": "shell",
	"rs": "rust", "md": "markdown", "yml": "yaml", "kt": "kotlin", "kts": "kotlin",
	"ps1": "powershell", "pwsh": "powershell", "cpp": "c++", "cxx": "c++", "hpp": "c++",
	"h": "c", "cs": "csharp", "rb": "ruby", "golang": "go", "patch": "patch", "diff": "patch",
	"dockerfile": "dockerfile", "toml": "toml", "jsonc": "json", "html": "html", "xml": "xml",
}

type highlightDTO struct {
	Filetype string          `json:"filetype"`
	Lines    []lineTokensDTO `json:"lines"`
}

// highlight(lang, text): stateless one-shot highlighting for chat code blocks. Never touches
// the editor's document (cur). lang is a fence name or filetype; unknown -> detect by a
// "file.<lang>" name, then by the first line.
func jsHighlight(_ js.Value, args []js.Value) any {
	lang := strings.ToLower(strings.TrimSpace(argStr(args, 0)))
	text := argStr(args, 1)
	d := &doc{text: text, lines: splitLines(text)}
	d.states = make([]highlight.State, len(d.lines))
	d.matches = make([]highlight.LineMatch, len(d.lines))
	var syn *syntaxEntry
	if a, ok := langAliases[lang]; ok {
		syn = byFiletype[a]
	}
	if syn == nil && lang != "" {
		syn = byFiletype[lang]
	}
	if syn == nil && lang != "" {
		syn = detect("file."+lang, d.lines)
	}
	if syn == nil {
		syn = detect("", d.lines)
	}
	d.setSyntax(syn)
	return mustJSON(highlightDTO{Filetype: d.ft, Lines: tokenizeDoc(d, 0, len(d.lines))})
}

// find(query, fromLine, fromCol, backwards, regex, ignoreCase)
func jsFind(_ js.Value, args []js.Value) any {
	q := argStr(args, 0)
	if q == "" {
		return mustJSON(findDTO{MatchIndex: -1})
	}
	pat := q
	if !argBool(args, 4, false) {
		pat = regexp.QuoteMeta(q)
	}
	if argBool(args, 5, true) {
		pat = "(?i)" + pat
	}
	re, err := regexp.Compile(pat)
	if err != nil {
		return mustJSON(findDTO{MatchIndex: -1, Error: err.Error()})
	}
	all := re.FindAllStringIndex(cur.text, 5000)
	all = filterEmpty(all)
	if len(all) == 0 {
		return mustJSON(findDTO{MatchIndex: -1})
	}
	from := cur.offset(argInt(args, 1, 0), argInt(args, 2, 0))
	idx := -1
	if argBool(args, 3, false) {
		for i := len(all) - 1; i >= 0; i-- {
			if all[i][0] < from {
				idx = i
				break
			}
		}
		if idx < 0 {
			idx = len(all) - 1
		}
	} else {
		for i, m := range all {
			if m[0] >= from {
				idx = i
				break
			}
		}
		if idx < 0 {
			idx = 0
		}
	}
	sl, sc := cur.loc(all[idx][0])
	el, ec := cur.loc(all[idx][1])
	return mustJSON(findDTO{Found: true, StartLine: sl, StartCol: sc, EndLine: el, EndCol: ec, TotalMatches: len(all), MatchIndex: idx})
}

func filterEmpty(in [][]int) [][]int {
	out := in[:0]
	for _, m := range in {
		if m[1] > m[0] {
			out = append(out, m)
		}
	}
	return out
}

var bracePairs = map[rune]rune{'(': ')', '[': ']', '{': '}'}
var braceOpen = map[rune]rune{')': '(', ']': '[', '}': '{'}

// matchBracket(line, col): checks the char at col, then the char before it
// (cursor just after a brace), like micro's matchbrace.
func jsMatchBracket(_ js.Value, args []js.Value) any {
	line, col := argInt(args, 0, 0), argInt(args, 1, 0)
	if line < 0 || line >= len(cur.lines) {
		return mustJSON(bracketDTO{})
	}
	runes := []rune(string(cur.lines[line]))
	for _, c := range []int{col, col - 1} {
		if c < 0 || c >= len(runes) {
			continue
		}
		ch := runes[c]
		off := cur.offset(line, c)
		if closer, ok := bracePairs[ch]; ok {
			if m := scanBrace(off, ch, closer, true); m >= 0 {
				ml, mc := cur.loc(m)
				return mustJSON(bracketDTO{Matched: true, Line: line, Col: c, MatchLine: ml, MatchCol: mc, Char: string(ch)})
			}
		} else if opener, ok := braceOpen[ch]; ok {
			if m := scanBrace(off, ch, opener, false); m >= 0 {
				ml, mc := cur.loc(m)
				return mustJSON(bracketDTO{Matched: true, Line: line, Col: c, MatchLine: ml, MatchCol: mc, Char: string(ch)})
			}
		}
	}
	return mustJSON(bracketDTO{})
}

func scanBrace(off int, self, other rune, forward bool) int {
	depth := 0
	t := cur.text
	if forward {
		for i, r := range t[off:] {
			switch r {
			case self:
				depth++
			case other:
				depth--
				if depth == 0 {
					return off + i
				}
			}
		}
		return -1
	}
	for i := off + 1; i > 0; {
		r, sz := utf8.DecodeLastRuneInString(t[:i])
		i -= sz
		switch r {
		case self:
			depth++
		case other:
			depth--
			if depth == 0 {
				return i
			}
		}
	}
	return -1
}

func jsListFiletypes(_ js.Value, _ []js.Value) any {
	out := make([]string, 0, len(syntaxes))
	for _, s := range syntaxes {
		out = append(out, s.header.FileType)
	}
	return mustJSON(out)
}

func main() {
	loadSyntaxes()
	api := js.Global().Get("Object").New()
	fns := map[string]func(js.Value, []js.Value) any{
		"open":           jsOpen,
		"setFiletype":    jsSetFiletype,
		"detectFiletype": jsDetectFiletype,
		"getState":       jsGetState,
		"getContent":     jsGetContent,
		"applyEdit":      jsApplyEdit,
		"replaceRange":   jsReplaceRange,
		"undo":           jsUndo,
		"redo":           jsRedo,
		"markSaved":      jsMarkSaved,
		"tokenize":       jsTokenize,
		"find":           jsFind,
		"matchBracket":   jsMatchBracket,
		"listFiletypes":  jsListFiletypes,
		"highlight":      jsHighlight,
	}
	for name, fn := range fns {
		api.Set(name, js.FuncOf(fn))
	}
	api.Set("version", engineVersion)
	js.Global().Set("OrbitMicro", api)
	if cb := js.Global().Get("__orbitMicroReady"); cb.Type() == js.TypeFunction {
		cb.Invoke()
	}
	select {}
}
