# Make BolPOS look and feel like WorkLore

WorkLore is an app Shubham built with Claude for project teams. Shubham likes how it looks and works, and wants BolPOS to feel like it came from the same maker. This folder holds everything needed. You don't need access to WorkLore.

**Carry over the look and the way of thinking. Don't copy WorkLore's pages or features.** BolPOS keeps its own features and flows.

## Do this, in this order
1. Look at every picture in `pictures/`. 1 to 9 are the real WorkLore. 10 to 16 are BolPOS drawn with this kit. Picture 10 is the target for the billing screen.
2. Read `look.css`. The values in it are WorkLore's real ones, except the last part, which is the waves. Use them exactly. Don't pick "similar" colours, and don't start from a component library's theme.
3. Open `example-bolpos.html` in a browser and click through it, light and dark. Billing, Kitchen, Report and the start of a shift are drawn; the round button with initials switches between them. It was made from two screenshots, so the real app wins wherever they differ. Amounts, people and the voice are made up.
4. Replace the app's own colours, font, corners, buttons and spacing with these. Don't lay this on top of the old style: remove the old one, or the two will fight.
5. Redo **billing** first, and only that. Show Shubham a screenshot beside picture 10. Go on to other pages after they say yes.
6. Copy this file into the repository (for example `docs/look.md`) and point to it from `CLAUDE.md` or the project's instructions, so every later session follows it too.

Not a web app? Carry the values in `look.css` over to that toolkit's theme (Flutter, Compose, WPF and so on) and keep the rules below.

## BolPOS billing: what to keep and what to change
Seen in two screenshots: the current grey screen, and the proposed one with yellow and orange waves.

**Keep from the proposed screen.** Its ideas are good, only the clothes are wrong:
- The table's name on top of the bill, and each table showing its amount.
- The count on a dish that is already on the bill.
- "2 Samosa, 1 Veg Biryani added" with Undo, right where you spoke.
- One total with the GST in small words, instead of four lines of sums.
- **The waves.** Shubham wants them. See "The waves" below: same shapes and colours, still, and easy to read on.

**Change:**
| Now | Instead |
|---|---|
| Sidebar, or eleven tabs in a row | A top bar with only what this person needs (see rule 9) |
| Yellow for the chosen table, Add, the mic and every payment | Chosen is black. Orange is only the next step. The yellow may stay in the logo |
| Send KOT, Cash, UPI and Card all filled at once | Only the next step is filled |
| Discount, Split and Khata as loose words | Small outlines, because they can be tapped |
| Tables that show only an amount | Time, what they wait for, and the amount |

## Nine rules for the counter
The ideal POS is one the cashier barely looks at. A customer is waiting, so it answers "what did they order, and what do they owe?" in a second.
1. **One screen for the whole rush.** Tables, dishes, bill and payment. Cash and UPI open inside the bill, not in a window (picture 12).
2. **Nothing moves.** The total, Send KOT and the payments keep their exact place whatever the bill holds. When there is nothing to send, that place holds a quiet line instead. Dishes stay in an order the owner sets, best sellers first, and never sort themselves.
3. **Big targets, few words.** Dish names 20, the total 52, both larger than WorkLore's sizes. A dish on the bill is solid with a dark outline and its count.
4. **One obvious next step.** Not sent: Send KOT is orange. All sent: the three payments turn black. Paying: "Paid, print the bill" is orange.
5. **Tables tell their story.** Free, Ordering, Waiting, Eating or Paying, with the minutes. Only a table that waits too long gets the amber outline. The drawing uses 20 minutes; the owner should set it.
6. **Mistakes are cheap.** The speak box always says the last thing that happened, with Undo beside it, and Undo can be pressed again for the step before. Only cancelling a dish the kitchen already has asks first.
7. **Speaking is as good as tapping.** Speak is the largest control. While listening the box turns black and shows the words as they come. Afterwards it shows both what it heard and what it understood. Nothing goes to the kitchen until Send KOT is pressed, or the person says "send KOT" themselves.
8. **It never stops.** Without internet a small line says billing still works. A KOT that did not print covers the tabs in red until someone answers it (picture 13). It's the only strong red in the app.
9. **Each person sees their own job.** Cashier: billing. Kitchen: orders only, longest waiting first, readable from two steps away. Owner: how today is going, and what needs them.

**These need more than styling.** Check what the app can already do, and tell Shubham before building anything that's missing: the time on a table, the kitchen pressing Ready (which turns Waiting into Eating), printing the bill (which turns it into Paying), undoing several steps, noticing a failed print, billing without internet, and a role for each person. If something isn't there yet, leave its place out. Never show a made-up time or state.

## The waves
This is the one thing here that is not from WorkLore. Shubham asked for it after seeing the flat version, so where a WorkLore rule below says "grey page", read "waves".
- **Two strengths.** `data-waves="calm"` is pale, for the pages people look at for hours. `data-waves="full"` is only for the start of a shift and other nearly empty pages.
- The attribute on `<html>` turns them on, and `waves.svg` goes in as the first thing in `<body>`. Colours and values are at the end of `look.css`, for light and dark. Without `data-waves` the same app is flat.
- They fill the window, stay put while the page scrolls, and never move or fade.
- **No list sits straight on them.** It goes in a `.card.soft`. The one thing that matters stays in a solid `.card`. Only titles, tabs and one short sentence may sit on the waves.
- Grey words and thin lines are darker and warmer here than in WorkLore, so they stay readable on yellow and peach. Use `--mut`, `--line` and `--edge`, not the grey values from the flat look.
- Nothing else becomes yellow. Chosen is still black and the next step still orange.
- Don't add blur, a second pattern, or waves inside cards or windows.

## The question before every page
**"Why would someone open this? What do they want to see or know first?"** Ask it for each person (cashier, manager, owner) and each moment. Lead with that answer. Everything else is quieter, or behind a click.

| Page | Why it's opened | So it leads with |
|---|---|---|
| Billing | Someone is ordering, or wants to pay | Speak or tap, this bill, one next step |
| Report | "How is today going, does anything need me?" | One sentence, then what needs them, then the rest |
| Menu (not drawn) | "I need that one dish, to change it" | A search, then plain rows |
| Kitchen | "What do I cook now?" | The order that has waited longest |
| Khata, Stock and the rest | Not drawn | Work out the answer first, and check it with Shubham |

## The look in ten lines
1. **Calm.** In WorkLore a pale grey page `#f5f5f7`, near-black words `#1c1c1e` and grey `#606066`. In BolPOS the waves are the only decoration, and everything on them stays white, black and quiet.
2. **One white card for the one thing that matters.** Radius 24, no border, no shadow. In WorkLore the rest sits straight on the grey page, split by thin 1px lines. On the waves it goes in soft cards. Two cards only when there really are two jobs, such as the dishes and the bill.
3. **One orange button per page** (`#c8401c`, dark mode `#ff7a52`), for the most useful next step. Orange is otherwise only a small dot for "new", the keyboard ring, and at most one pale "next" box.
4. **What is chosen is black, not orange.** Tabs and chips: a black pill with white words. In dark mode a white pill.
5. **Round things.** Buttons, tabs, inputs and search are full pills, 42 high. Cards 24, windows 18, rows 14, pictures 12.
6. **Figtree**, in `fonts/`, so it works offline. Text 16, small 14, part titles 18 at weight 600, page title or one big number 34 at 700. BolPOS adds 20 for dish names and 52 for the total. No other sizes without a reason, no capitals-only labels.
7. **Room to breathe.** 36 left and right, 18 between parts, 26 by 30 inside a card, rows at least 56 high.
8. **Top bar, no sidebar.** Place name, tabs, a search in the middle (Ctrl+K), light or dark, the person. In BolPOS the speak-or-type box replaces that search and sits on the page. The bar has no line or colour of its own.
9. **Thin line icons**, 24 box, 1.6 stroke, round ends (`icons.svg`). Coloured only to say what kind of thing it is.
10. **Light and dark are equal.** Both come from the same names in `look.css`. Never write a colour in a page.

## What can be clicked looks it
| Kind | Class | For |
|---|---|---|
| Filled orange | `.btn.main` | The one most useful next step |
| Thin outline | `.btn`, `.btn.small` | Every other action. A small + in front when it adds something |
| Words with a small arrow | `.go` | Only opens something |
| Underlined, in a sentence | | A link inside text |

Grey words can never be clicked. Picking one of a few is a row of chips (`.picks`), not a dropdown. A destructive action is an outline with red words, and never the loudest thing.

## Patterns to use
- **A sentence instead of number boxes.** "₹ 18,420 so far today. That is a little more than last Thursday by now." Not four tiles with KPIs.
- **"Two things need you"**: one short list, each with its action right there. When it's empty, say so in a line or leave it out.
- **Lists are rows**: a picture or initials, a name with a grey line under it, the value on the right, then the action. No column headings, no zebra stripes, no grid of borders.
- **Things with a picture are tiles**: 3:2 picture, name, small grey line. No photo yet: a line icon in its kind's colour. Never a made-up photo.
- **Everyone has one colour**, for their initials and name, everywhere. Never orange, red or amber.
- **Amounts** use even-width digits (`.sum`), sit on the right, and read `₹ 1,240`. The total is the largest thing on the bill (52).
- **Comparing amounts**: one thin grey bar per row with its number. No rainbow charts, no legends.
- **Every change can be undone.** On billing the speak box shows it with Undo. On other pages a short black bar at the bottom does. Ask "are you sure?" only for what can't be undone.
- **Windows** are small, have a title that says what will happen ("Take ₹ 350"), and end with Cancel and one orange button. Typed words are never lost by a click outside.
- **Ctrl+K** finds things and does things, from one box.
- **Warnings are rare.** Amber words (`.risk`) only for a real risk, such as "2 left". Red only for errors and deleting.

## Words
Short and plain, as one person would say it to another. "Take payment", "Give back ₹ 50", "Nothing needs you today". Name the thing the same way everywhere. Say what happened, not "Success!". No exclamation marks, emoji, or jargon such as "transaction". Words the counter already uses, such as KOT and khata, stay.

## If it looks like this, it's wrong
Go through this list with a screenshot before showing any page:
- A dark or coloured sidebar, or a coloured top bar.
- A row of statistic boxes at the top, each with an icon in a tinted square.
- Cards inside cards, or cards with borders and shadows. Only menus, windows and the bar at the bottom have a shadow.
- More than one orange button, or orange tabs, headings, icons or prices.
- Blur, glowing edges, or any decoration besides the waves. Yellow, blue or purple buttons.
- A table with a header row. Shubham called that "old school".
- Square or slightly rounded buttons, or buttons of different heights beside each other. The one exception is `.btn.small` in rows and headings.
- Coloured badges on every row. If everything is marked, nothing is.
- Things that slide, bounce or fade in. Only the small sound bars move, while it listens.
- Grey words that turn out to be clickable.
- A page where you can't say in one second what comes first.

## Only for a POS
WorkLore is used with a mouse. These two are additions, not WorkLore's own:
- **Touch screens:** put `data-touch` on `<html>`, as the BolPOS drawing does. Buttons grow from 42 to 52 and rows from 56 to 64. The look stays the same.
- **Speed at the counter:** tapping a dish adds it at once, with no window in between.

## Shubham's taste, in their own words and choices
Likes Anytype, Apple's iOS and macOS, rustyfiles and ytm-rs. "Clean, neat, clear, intuitive", not too fancy, not too much animation, with a light and dark switch. Dislikes clutter and too many things asking for attention. Wants what can be clicked to look clickable. Likes short, helpful hints, one at a time, that can be closed.

## What is in this folder
| File | What it is |
|---|---|
| `look.css` | All values and parts. Link it as it is, or carry the values over |
| `icons.svg` | Line icons as symbols (`i-search`, `i-cash`, ...). The POS ones, from `i-minus` on, were drawn for this kit in the same style |
| `waves.svg` | The background, redrawn from Shubham's picture |
| `fonts/` | Figtree, free to ship under the licence beside it |
| `example-bolpos.html` | BolPOS, drawn and clickable. Needs `look.css` and `fonts/` beside it |
| `pictures/` | 1 to 9 WorkLore, 10 to 16 BolPOS drawn in its look. All people and data are made up |
