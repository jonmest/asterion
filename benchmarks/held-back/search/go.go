package main

import (
	"benchmarks/shared"
	"cmp"
	"fmt"
	"maps"
	"math"
	"slices"
	"strings"
	"unicode"
	"unicode/utf8"
)

type document struct{ title, text string }

type entry struct {
	document int
	times    int
}

type index struct {
	documents []document
	entries   map[string][]entry
}

type question struct{ wanted, unwanted []string }

type hit struct {
	title   string
	score   float64
	extract string
}

// Words that are in nearly every text and say nothing.
var emptyWords = []string{"the", "a", "and", "of", "with", "for"}

// The words of a text in small letters, without the signs around them.
func wordsOf(text string) []string {
	var words []string
	for _, word := range strings.Fields(strings.ToLower(text)) {
		word = strings.TrimFunc(word, func(r rune) bool { return !unicode.IsLetter(r) })
		if word != "" && !slices.Contains(emptyWords, word) {
			words = append(words, stem(word))
		}
	}
	return words
}

// `cakes` and `cake` are the same word for a search.
func stem(word string) string {
	if utf8.RuneCountInString(word) > 3 {
		return strings.TrimSuffix(word, "s")
	}
	return word
}

func (i *index) add(d document) {
	number := len(i.documents)
	i.documents = append(i.documents, d)
	counts := map[string]int{}
	for _, word := range wordsOf(d.title + " " + d.text) {
		counts[word]++
	}
	for word, times := range counts {
		i.entries[word] = append(i.entries[word], entry{number, times})
	}
}

func questionOf(text string) question {
	var q question
	for _, word := range strings.Fields(text) {
		if strings.HasPrefix(word, "-") {
			q.unwanted = append(q.unwanted, wordsOf(word)...)
		} else {
			q.wanted = append(q.wanted, wordsOf(word)...)
		}
	}
	return q
}

// The documents that have a word, each with how much the word says about it.
func (i *index) scores(word string) map[int]float64 {
	entries := i.entries[word]
	weight := math.Log(float64(len(i.documents))/float64(max(len(entries), 1))) + 1
	scores := map[int]float64{}
	for _, e := range entries {
		scores[e.document] = math.Sqrt(float64(e.times)) * weight
	}
	return scores
}

func (i *index) search(q question, most int) []hit {
	if len(q.wanted) == 0 {
		return nil
	}
	found := i.scores(q.wanted[0])
	for _, word := range q.wanted[1:] {
		others := i.scores(word)
		for document := range found {
			if more, ok := others[document]; ok {
				found[document] += more
			} else {
				delete(found, document)
			}
		}
	}
	for _, word := range q.unwanted {
		for _, e := range i.entries[word] {
			delete(found, e.document)
		}
	}
	best := slices.SortedFunc(maps.Keys(found), func(one, other int) int {
		return cmp.Or(cmp.Compare(found[other], found[one]), cmp.Compare(one, other))
	})
	var hits []hit
	for _, number := range best[:min(most, len(best))] {
		d := i.documents[number]
		hits = append(hits, hit{d.title, found[number], extract(d.text, q.wanted)})
	}
	return hits
}

// A few words around the first one that was asked for.
func extract(text string, wanted []string) string {
	words := strings.Fields(text)
	at := slices.IndexFunc(words, func(word string) bool {
		return slices.ContainsFunc(wordsOf(word), func(w string) bool { return slices.Contains(wanted, w) })
	})
	from := max(at-2, 0)
	return "..." + strings.Join(words[from:min(from+5, len(words))], " ") + "..."
}

// Texts to search in

var nouns = []string{"tea", "cakes", "bread", "milk", "gardens", "books", "trains", "letters", "bridges", "stones"}
var others = []string{"old", "Green", "quiet,", "warm", "(small)", "distant", "sweet", "the", "and", "of", "bright.", "heavy"}

func documentOf(number int64) document {
	var words []string
	for _, choice := range shared.Numbers(int(number%40)+20, 1000+number) {
		list := others
		if choice%3 == 0 {
			list = nouns
		}
		words = append(words, list[int(choice)%len(list)])
	}
	return document{fmt.Sprintf("Page %d about %s", number, nouns[number%10]), strings.Join(words, " ")}
}

func main() {
	var documents []document
	for number := range int64(shared.Size()) {
		documents = append(documents, documentOf(number))
	}
	questions := []string{"tea cake", "old bridges -milk", "books", "quiet trains stone -tea -bread", "castle"}
	shared.Run(func() string {
		i := &index{entries: map[string][]entry{}}
		for _, d := range documents {
			i.add(d)
		}
		var titles []string
		sum, extracts := 0.0, 0
		for _, text := range questions {
			for _, h := range i.search(questionOf(text), 3) {
				titles = append(titles, h.title)
				sum += h.score
				extracts += utf8.RuneCountInString(h.extract)
			}
		}
		return fmt.Sprintf("%d/%.4f/%d/%d", len(titles), sum, extracts, len(strings.Join(titles, ",")))
	})
}
