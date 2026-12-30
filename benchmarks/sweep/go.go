// The cases of `ours.ast` for which Go has the same in its library, or in a loop that everybody writes.
// They have the same names.
package main

import (
	"cmp"
	"encoding/json"
	"fmt"
	"maps"
	"math"
	"math/bits"
	"os"
	"slices"
	"strconv"
	"strings"
	"time"
	"unicode"
	"unicode/utf8"
)

// What the cases give, so that the compiler does not leave them out.
var sink int64

var sizes []int

func measured[D any](make func(int) D, run func(D) int64, size int) int64 {
	begin := time.Now()
	best := int64(math.MaxInt64)
	for rounds := 0; rounds < 1 || rounds < 40 && time.Since(begin) < 8*time.Millisecond; rounds++ {
		items := make(size)
		start := time.Now()
		sink += run(items)
		best = min(best, time.Since(start).Microseconds())
	}
	return best
}

func once[D any](name string, make func(int) D, run func(D) int64) {
	line := name
	for _, size := range sizes {
		line += fmt.Sprintf("|%d", measured(make, run, size))
	}
	fmt.Println(line)
}

func each(name string, change func(int64) int64) {
	once(name, numbers, func(items []int64) int64 {
		var sum int64
		for _, item := range items {
			sum += change(item)
		}
		return sum
	})
}

func eachWord(name string, change func(string) int64) {
	once(name, words, func(items []string) int64 {
		var sum int64
		for _, item := range items {
			sum += change(item)
		}
		return sum
	})
}

func numbers(size int) []int64 {
	items := make([]int64, size)
	for at := range items {
		items[at] = int64(at) * 7919 % 1000003
	}
	return items
}

func words(size int) []string {
	items := make([]string, size)
	for at := range items {
		items[at] = "w" + strconv.Itoa(at*7919%100003)
	}
	return items
}

func text(size int) string { return strings.Join(words(size), " ") }

func same(size int) int { return size }

func table(size int) map[int64]int64 {
	table := map[int64]int64{}
	for _, item := range numbers(size) {
		table[item] = item + 1
	}
	return table
}

type both struct {
	table map[int64]int64
	keys  []int64
}

func tableAndKeys(size int) both { return both{table(size), numbers(size)} }

type point struct {
	x    int64
	name string
}

func points(size int) []point {
	items := make([]point, size)
	for at, number := range numbers(size) {
		items[at] = point{number, "p" + strconv.FormatInt(number%997, 10)}
	}
	return items
}

func is(yes bool) int64 {
	if yes {
		return 1
	}
	return 0
}

func main() {
	for _, argument := range os.Args[1:] {
		size, err := strconv.Atoi(argument)
		if err != nil {
			panic(err)
		}
		sizes = append(sizes, size)
	}
	arrays()
	sorting()
	ofMaps()
	texts()
	ofNumbers()
	failures()
	patterns()
}

func arrays() {
	once("array.repeat", same, func(n int) int64 { return int64(len(slices.Repeat([]int64{1}, n))) })
	once("array.get as items[at]", numbers, func(items []int64) int64 {
		var sum int64
		for at := range len(items) {
			sum += items[at]
		}
		return sum
	})
	once("array.contains", numbers, func(items []int64) int64 { return is(slices.Contains(items, -1)) })
	once("array.position", numbers, func(items []int64) int64 {
		return int64(slices.IndexFunc(items, func(item int64) bool { return item < 0 }))
	})
	once("array.push", same, func(n int) int64 {
		var items []int64
		for at := range n {
			items = append(items, int64(at))
		}
		return int64(len(items))
	})
	once("array.set as items[at] = item", numbers, func(items []int64) int64 {
		for at := range items {
			items[at] = 7
		}
		return items[0]
	})
	once("array.insert", numbers, func(items []int64) int64 { return int64(len(slices.Insert(items, 0, 1))) })
	once("array.remove", numbers, func(items []int64) int64 { return int64(len(slices.Delete(items, 0, 1))) })
	once("array.concat", numbers, func(items []int64) int64 { return int64(len(slices.Concat(items, items))) })
	once("array.flatten", func(n int) [][]int64 { return slices.Collect(slices.Chunk(numbers(n), 10)) },
		func(items [][]int64) int64 { return int64(len(slices.Concat(items...))) })
	once("array.reverse", numbers, func(items []int64) int64 {
		reversed := slices.Clone(items)
		slices.Reverse(reversed)
		return reversed[0]
	})
	once("array.chunks", numbers, func(items []int64) int64 {
		return int64(len(slices.Collect(slices.Chunk(items, 10))))
	})
	once("array.windows", numbers, func(items []int64) int64 {
		var windows [][]int64
		for at := 0; at+3 <= len(items); at++ {
			windows = append(windows, items[at:at+3])
		}
		return int64(len(windows))
	})
	once("array.group_by", numbers, func(items []int64) int64 {
		groups := map[int64][]int64{}
		for _, item := range items {
			groups[item%100] = append(groups[item%100], item)
		}
		return int64(len(groups))
	})
	once("array.count_by", numbers, func(items []int64) int64 {
		counts := map[int64]int64{}
		for _, item := range items {
			counts[item%100]++
		}
		return int64(len(counts))
	})
	once("array.join", words, func(items []string) int64 { return int64(len(strings.Join(items, ", "))) })
	once("array == other", numbers, func(items []int64) int64 { return is(slices.Equal(items, slices.Clone(items))) })
	once("iter.map", numbers, func(items []int64) int64 {
		mapped := make([]int64, len(items))
		for at, item := range items {
			mapped[at] = item + 1
		}
		return mapped[0]
	})
	once("iter.filter", numbers, func(items []int64) int64 {
		var even []int64
		for _, item := range items {
			if item%2 == 0 {
				even = append(even, item)
			}
		}
		return int64(len(even))
	})
	once("iter.sum", numbers, func(items []int64) int64 {
		var sum int64
		for _, item := range items {
			sum += item
		}
		return sum
	})
	once("iter.any", numbers, func(items []int64) int64 {
		return is(slices.ContainsFunc(items, func(item int64) bool { return item < 0 }))
	})
	once("array.min", numbers, func(items []int64) int64 { return slices.Min(items) })
	once("array.max", numbers, func(items []int64) int64 { return slices.Max(items) })
}

func sorting() {
	once("array.sort", numbers, func(items []int64) int64 {
		sorted := slices.Clone(items)
		slices.Sort(sorted)
		return sorted[0]
	})
	once("array.sort of texts", words, func(items []string) int64 {
		sorted := slices.Clone(items)
		slices.Sort(sorted)
		return int64(len(sorted[0]))
	})
	once("array.sort_by", numbers, func(items []int64) int64 {
		sorted := slices.Clone(items)
		slices.SortStableFunc(sorted, func(one, other int64) int { return cmp.Compare(one%1000, other%1000) })
		return sorted[0]
	})
	once("array.sort_by a field with a text", points, func(items []point) int64 {
		sorted := slices.Clone(items)
		slices.SortStableFunc(sorted, func(one, other point) int { return strings.Compare(one.name, other.name) })
		return sorted[0].x
	})
	once("array.sort_with", numbers, func(items []int64) int64 {
		sorted := slices.Clone(items)
		slices.SortStableFunc(sorted, func(one, other int64) int { return cmp.Compare(other, one) })
		return sorted[0]
	})
	once("array.distinct", numbers, func(items []int64) int64 {
		seen := map[int64]bool{}
		var distinct []int64
		for _, item := range items {
			if !seen[item] {
				seen[item] = true
				distinct = append(distinct, item)
			}
		}
		return int64(len(distinct))
	})
}

func ofMaps() {
	once("map.get", tableAndKeys, func(b both) int64 {
		var sum int64
		for _, key := range b.keys {
			sum += b.table[key]
		}
		return sum
	})
	once("map.contains", tableAndKeys, func(b both) int64 {
		var sum int64
		for _, key := range b.keys {
			if _, ok := b.table[key]; ok {
				sum++
			}
		}
		return sum
	})
	once("map.insert", numbers, func(items []int64) int64 {
		table := map[int64]int64{}
		for _, item := range items {
			table[item] = item
		}
		return int64(len(table))
	})
	once("map.insert with texts", words, func(items []string) int64 {
		table := map[string]int64{}
		for _, item := range items {
			table[item] = 1
		}
		return int64(len(table))
	})
	once("map.insert with records", points, func(items []point) int64 {
		table := map[point]int64{}
		for _, item := range items {
			table[item] = 1
		}
		return int64(len(table))
	})
	once("map.update", tableAndKeys, func(b both) int64 {
		for _, key := range b.keys {
			b.table[key]++
		}
		return int64(len(b.table))
	})
	once("map.remove", tableAndKeys, func(b both) int64 {
		for _, key := range b.keys {
			delete(b.table, key)
		}
		return int64(len(b.table))
	})
	once("map.keys", table, func(t map[int64]int64) int64 { return int64(len(slices.Collect(maps.Keys(t)))) })
	once("map in a loop", table, func(t map[int64]int64) int64 {
		var sum int64
		for key, value := range t {
			sum += key + value
		}
		return sum
	})
	once("map == other", table, func(t map[int64]int64) int64 { return is(maps.Equal(t, maps.Clone(t))) })
}

func texts() {
	bytes := func(n int) []byte { return []byte(text(n)) }
	once("string.from_bytes", bytes, func(b []byte) int64 { return is(utf8.Valid(b)) + int64(len(string(b))) })
	once("string.chars", text, func(t string) int64 { return int64(len([]rune(t))) })
	once("string.char_len", text, func(t string) int64 { return int64(utf8.RuneCountInString(t)) })
	once("string.contains", text, func(t string) int64 { return is(strings.Contains(t, "zz")) })
	once("string.split", text, func(t string) int64 { return int64(len(strings.Split(t, " "))) })
	once("string.words", text, func(t string) int64 { return int64(len(strings.Fields(t))) })
	once("string.replace", text, func(t string) int64 { return int64(len(strings.ReplaceAll(t, "w1", "x"))) })
	once("string.repeat", text, func(t string) int64 { return int64(len(strings.Repeat(t, 3))) })
	once("string.to_upper", text, func(t string) int64 { return int64(len(strings.ToUpper(t))) })
	once("string.to_lower", text, func(t string) int64 { return int64(len(strings.ToLower(t))) })
	once("string built in a loop", words, func(items []string) int64 {
		var t strings.Builder
		for _, item := range items {
			t.WriteString(item)
		}
		return int64(t.Len())
	})
	eachWord("string.starts_with", func(w string) int64 { return is(strings.HasPrefix(w, "w1")) })
	eachWord("string.ends_with", func(w string) int64 { return is(strings.HasSuffix(w, "1")) })
	eachWord("string.strip_prefix", func(w string) int64 { return int64(len(strings.TrimPrefix(w, "w"))) })
	eachWord("string.split_once", func(w string) int64 {
		before, _, _ := strings.Cut(w, "1")
		return int64(len(before))
	})
	eachWord("string.trim", func(w string) int64 { return int64(len(strings.TrimSpace(w))) })
	eachWord("string.pad_start", func(w string) int64 { return int64(len(fmt.Sprintf("%12s", w))) })
	eachWord("string.contains in short ones", func(w string) int64 { return is(strings.Contains(w, "99")) })
	eachWord("string.replace in short ones", func(w string) int64 { return int64(len(strings.ReplaceAll(w, "w", "v"))) })
	eachWord("string.to_upper of short ones", func(w string) int64 { return int64(len(strings.ToUpper(w))) })
	eachWord("string.chars of short ones", func(w string) int64 { return int64(len([]rune(w))) })
	eachWord("string of three parts", func(w string) int64 { return int64(len("a" + w + "b")) })
	eachWord("string of eleven parts", func(w string) int64 {
		return int64(len(w + "," + w + "," + w + "," + w + "," + w + "," + w))
	})
	eachWord("string < other", func(w string) int64 { return is(w < "w5") })
	each("char.is_letter", func(n int64) int64 { return is(unicode.IsLetter(rune(97 + n%26))) })
	each("char.to_upper", func(n int64) int64 { return int64(unicode.ToUpper(rune(97 + n%26))) })
}

func ofNumbers() {
	each("integer.count_ones", func(n int64) int64 { return int64(bits.OnesCount64(uint64(n))) })
	each("integer.leading_zeros", func(n int64) int64 { return int64(bits.LeadingZeros64(uint64(n))) })
	each("integer.shift_left", func(n int64) int64 { return n << 3 })
	each("integer.bit_and", func(n int64) int64 { return n & 255 })
	each("integer.to_base", func(n int64) int64 { return int64(len(strconv.FormatInt(n, 16))) })
	each("integer.parse", func(int64) int64 {
		number, _ := strconv.ParseInt("12345", 10, 64)
		return number
	})
	each("integer.parse that fails", func(int64) int64 {
		_, err := strconv.ParseInt("x", 10, 64)
		return is(err != nil)
	})
	each("integer.parse_base", func(int64) int64 {
		number, _ := strconv.ParseInt("3039", 16, 64)
		return number
	})
	each("integer % 7", func(n int64) int64 { return n % 7 })
	each("integer as text", func(n int64) int64 { return int64(len(strconv.FormatInt(n, 10))) })
	float := func(name string, change func(float64) float64) {
		each(name, func(n int64) int64 { return int64(change(float64(n))) })
	}
	float("float.floor", func(x float64) float64 { return math.Floor(x / 7) })
	float("float.round", func(x float64) float64 { return math.Round(x / 7) })
	float("float.sqrt", math.Sqrt)
	float("float.pow", func(x float64) float64 { return math.Pow(x, 1.5) })
	float("float.ln", func(x float64) float64 { return math.Log(x + 1) })
	float("float.sin", math.Sin)
	float("float.atan2", func(x float64) float64 { return math.Atan2(x, 3) })
	each("float.to_fixed", func(n int64) int64 { return int64(len(strconv.FormatFloat(float64(n)/7, 'f', 2, 64))) })
	each("float.parse", func(int64) int64 {
		number, _ := strconv.ParseFloat("3.14", 64)
		return int64(number)
	})
	each("float as text", func(n int64) int64 { return int64(len(strconv.FormatFloat(float64(n)/7, 'g', -1, 64))) })
	once("range in a loop", same, func(n int) int64 {
		var sum int64
		for number := range n {
			sum += int64(number)
		}
		return sum
	})
	once("array.debug", numbers, func(items []int64) int64 {
		written, _ := json.Marshal(items)
		return int64(len(written))
	})
}

var errEven = fmt.Errorf("even")

func odd(n int64) (int64, error) {
	if n%2 == 0 {
		return 0, errEven
	}
	return n, nil
}

func afterOdd(n int64) (int64, error) {
	number, err := odd(n)
	if err != nil {
		return 0, err
	}
	return number + 1, nil
}

func some(n int64) (int64, bool) { return n, n%8 != 0 }

func failures() {
	each("option.unwrap_or", func(n int64) int64 {
		if number, ok := some(n); ok {
			return number
		}
		return 1
	})
	each("result of a call, with match", func(n int64) int64 {
		number, err := odd(n)
		if err != nil {
			return 1
		}
		return number
	})
	each("result passed on with ?", func(n int64) int64 {
		number, _ := afterOdd(n)
		return number
	})
}

type bag struct {
	items []int64
	count int64
}

func (b bag) added(item int64) bag { return bag{append(b.items, item), b.count + 1} }

func patterns() {
	once("pattern: the same through a function", same, func(n int) int64 {
		var b bag
		for number := range n {
			b = b.added(int64(number))
		}
		return b.count
	})
	once("pattern: grid[y][x] = value", same, func(n int) int64 {
		grid := make([][]int64, n/100)
		for y := range grid {
			grid[y] = make([]int64, 100)
			for x := range grid[y] {
				grid[y][x] = 1
			}
		}
		return grid[0][0]
	})
	once("pattern: a map of arrays that grow", numbers, func(items []int64) int64 {
		table := map[int64][]int64{}
		for _, item := range items {
			table[item%4] = append(table[item%4], item)
		}
		return int64(len(table))
	})
	once("pattern: a field of a record in an array", points, func(items []point) int64 {
		for at := range items {
			items[at].x += 5
		}
		return items[0].x
	})
	once("pattern: a long array as a queue", numbers, func(items []int64) int64 {
		var sum int64
		for len(items) > 0 {
			sum += items[0]
			items = items[1:]
		}
		return sum
	})
	once("pattern: an array in a handler", numbers, func(items []int64) int64 {
		var all []int64
		add := func(item int64) { all = append(all, item) }
		for _, item := range items {
			add(item)
		}
		return int64(len(all))
	})
}
