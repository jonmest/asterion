package main

import (
	"benchmarks/shared"
	"cmp"
	"fmt"
	"slices"
	"strings"
)

type lesson struct {
	class, subject, teacher string
	pupils                  int
}

type room struct {
	name          string
	places        int
	hasLaboratory bool
}

type slot struct{ day, hour int }

type placed struct {
	lesson lesson
	slot   slot
	room   room
}

var rooms = []room{{"A1", 24, false}, {"A2", 30, false}, {"B1", 28, true}, {"hall", 60, false}}

func slots() []slot {
	var all []slot
	for day := range 5 {
		for hour := 1; hour <= 6; hour++ {
			all = append(all, slot{day, hour})
		}
	}
	slices.SortStableFunc(all, func(one, other slot) int {
		return cmp.Or(cmp.Compare(one.hour, other.hour), cmp.Compare(one.day, other.day))
	})
	return all
}

func needsLaboratory(subject string) bool { return subject == "chemistry" || subject == "physics" }

func (l lesson) fitsIn(r room) bool {
	return l.pupils <= r.places && (r.hasLaboratory || !needsLaboratory(l.subject))
}

// Whether two lessons at the same time get in each other's way.
func collide(one, other placed) bool {
	return one.slot == other.slot && (one.room.name == other.room.name ||
		one.lesson.teacher == other.lesson.teacher || one.lesson.class == other.lesson.class)
}

// A class has a subject only once a day.
func isTwiceADay(one, other placed) bool {
	return one.slot.day == other.slot.day && one.lesson.class == other.lesson.class &&
		one.lesson.subject == other.lesson.subject
}

func isAllowed(plan []placed, p placed) bool {
	return !slices.ContainsFunc(plan, func(old placed) bool { return collide(old, p) || isTwiceADay(old, p) })
}

// Every place where a lesson can still go. Early hours come first.
func choices(plan []placed, l lesson) []placed {
	var found []placed
	for _, s := range slots() {
		for _, r := range rooms {
			if p := (placed{l, s, r}); l.fitsIn(r) && isAllowed(plan, p) {
				found = append(found, p)
			}
		}
	}
	return found
}

func complete(plan []placed, lessons []lesson) ([]placed, bool) {
	if len(lessons) == 0 {
		return plan, true
	}
	// The lesson that has the fewest choices is the hardest, so it comes first.
	hardest, best := 0, choices(plan, lessons[0])
	for at, l := range lessons[1:] {
		if found := choices(plan, l); len(found) < len(best) {
			hardest, best = at+1, found
		}
	}
	rest := slices.Concat(lessons[:hardest], lessons[hardest+1:])
	for _, choice := range best {
		if whole, ok := complete(append(slices.Clone(plan), choice), rest); ok {
			return whole, true
		}
	}
	return nil, false
}

// The hours in which a class waits between two lessons.
func gaps(plan []placed) int {
	type classDay struct {
		class string
		day   int
	}
	days := map[classDay][]int{}
	for _, p := range plan {
		key := classDay{p.lesson.class, p.slot.day}
		days[key] = append(days[key], p.slot.hour)
	}
	sum := 0
	for _, hours := range days {
		sum += slices.Max(hours) - slices.Min(hours) + 1 - len(hours)
	}
	return sum
}

func (p placed) String() string {
	days := []string{"Mo", "Tu", "We", "Th", "Fr"}
	return fmt.Sprintf("%s%d %s %s %s", days[p.slot.day], p.slot.hour, p.room.name, p.lesson.class, p.lesson.subject)
}

func lessonsOf(classes int) []lesson {
	subjects := []struct {
		name  string
		times int
	}{{"maths", 3}, {"chemistry", 2}, {"music", 1}, {"history", 2}, {"physics", 1}}
	var all []lesson
	for number := range classes {
		for _, subject := range subjects {
			for range subject.times {
				teacher := fmt.Sprintf("%s teacher %d", subject.name, number%2)
				all = append(all, lesson{fmt.Sprintf("class %d", number+1), subject.name, teacher, 22 + number*3%9})
			}
		}
	}
	return all
}

func main() {
	lessons := lessonsOf(shared.Size())
	shared.Run(func() string {
		plan, ok := complete(nil, lessons)
		if !ok {
			return "there is no plan"
		}
		first := slices.MinFunc(plan, func(one, other placed) int {
			return cmp.Or(cmp.Compare(one.slot.day, other.slot.day), cmp.Compare(one.slot.hour, other.slot.hour),
				strings.Compare(one.room.name, other.room.name))
		})
		return fmt.Sprintf("%d/%d/%s", len(plan), gaps(plan), strings.ReplaceAll(first.String(), " ", "_"))
	})
}
