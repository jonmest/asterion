package main

import (
	"benchmarks/shared"
	"errors"
	"fmt"
	"maps"
	"slices"
	"strings"
)

type kind int

const (
	private kind = iota
	business
	savings
)

type status int

const (
	open status = iota
	blocked
	closed
)

type account struct {
	number     int64
	owner      string
	kind       kind
	status     status
	balance    int64
	spentToday int64
	history    []entry
}

type entry struct {
	day, other, amount int64
	text               string
}

type transfer struct {
	from, to, amount, day int64
	text                  string
}

type refused struct {
	transfer transfer
	reason   error
}

type bank struct {
	accounts map[int64]*account
	day      int64
	refused  []refused
	fees     int64
}

var (
	errNoAccount = errors.New("no such account")
	errSame      = errors.New("same account")
	errNotOpen   = errors.New("not open")
	errNotEnough = errors.New("not enough")
	errOwner     = errors.New("only to the owner")
)

type tooMuchToday struct{ limit int64 }

func (e tooMuchToday) Error() string { return fmt.Sprintf("more than %d", e.limit) }

func openAccount(number int64) *account {
	a := &account{
		number:  number,
		owner:   fmt.Sprintf("customer %d", number/3),
		balance: 50000 + number*37%10000,
	}
	switch number % 5 {
	case 0:
		a.kind = business
	case 1:
		a.kind = savings
	}
	switch number % 23 {
	case 7:
		a.status = closed
	case 11:
		a.status = blocked
	}
	return a
}

// How much may leave an account in one day.
func (k kind) dailyLimit() int64 {
	switch k {
	case business:
		return 100000
	case savings:
		return 5000
	}
	return 20000
}

// How far below 0 an account may go.
func (k kind) credit() int64 {
	switch k {
	case business:
		return 50000
	case savings:
		return 0
	}
	return 10000
}

// Business accounts pay for each transfer.
func (a *account) fee(amount int64) int64 {
	if a.kind == business {
		return 10 + amount/1000
	}
	return 0
}

func (b *bank) find(number int64) (*account, error) {
	a, ok := b.accounts[number]
	if !ok {
		return nil, errNoAccount
	}
	if a.status != open {
		return nil, errNotOpen
	}
	return a, nil
}

// Looks at all rules, and gives both accounts if none of them is broken.
func (b *bank) check(t transfer) (from, to *account, err error) {
	if t.from == t.to {
		return nil, nil, errSame
	}
	if from, err = b.find(t.from); err != nil {
		return nil, nil, err
	}
	if to, err = b.find(t.to); err != nil {
		return nil, nil, err
	}
	if limit := from.kind.dailyLimit(); from.spentToday+t.amount > limit {
		return nil, nil, tooMuchToday{limit}
	}
	if from.kind == savings && from.owner != to.owner {
		return nil, nil, errOwner
	}
	if from.balance+from.kind.credit()-t.amount-from.fee(t.amount) < 0 {
		return nil, nil, errNotEnough
	}
	return from, to, nil
}

func (a *account) book(t transfer, amount, other int64) {
	a.balance += amount
	a.history = append(a.history, entry{t.day, other, amount, t.text})
}

func (b *bank) carryOut(t transfer) error {
	from, to, err := b.check(t)
	if err != nil {
		return err
	}
	fee := from.fee(t.amount)
	from.book(t, -t.amount-fee, to.number)
	from.spentToday += t.amount
	to.book(t, t.amount, from.number)
	b.fees += fee
	return nil
}

func (b *bank) handle(t transfer) {
	if t.day > b.day {
		b.day = t.day
		for _, a := range b.accounts {
			a.spentToday = 0
		}
	}
	if err := b.carryOut(t); err != nil {
		b.refused = append(b.refused, refused{t, err})
	}
}

// A line for each reason, and the sums that have to be right.
func (b *bank) report() string {
	reasons := map[string]int{}
	for _, r := range b.refused {
		reasons[r.reason.Error()]++
	}
	var lines []string
	for _, reason := range slices.Sorted(maps.Keys(reasons)) {
		lines = append(lines, fmt.Sprintf("%s=%d", reason, reasons[reason]))
	}
	total, entries := int64(0), 0
	for _, a := range b.accounts {
		total += a.balance
		entries += len(a.history)
	}
	lines = append(lines, fmt.Sprintf("total=%d", total), fmt.Sprintf("fees=%d", b.fees), fmt.Sprintf("entries=%d", entries))
	return strings.Join(lines, ",")
}

func main() {
	const count = 200
	var transfers []transfer
	for at, chance := range shared.Numbers(shared.Size(), 1000000000) {
		transfers = append(transfers, transfer{
			from: chance % count, to: chance / 1000 % (count + 3), amount: chance%9000 + 100,
			day: int64(at / 500), text: fmt.Sprintf("invoice %d", at),
		})
	}
	shared.Run(func() string {
		b := &bank{accounts: map[int64]*account{}}
		for number := range int64(count) {
			b.accounts[number] = openAccount(number)
		}
		for _, t := range transfers {
			b.handle(t)
		}
		return strings.ReplaceAll(b.report(), " ", "_")
	})
}
