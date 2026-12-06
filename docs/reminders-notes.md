# Notes for bus reminders

In December 2026 we built a "remind me before this bus" feature for the
iPhone app, with a local notification and a Live Activity, then set it
aside before merging. The code is gone. This is what it taught us: the
cases a reminder has to get right, most of them found in review rather
than by design. Read it before building reminders again, on either phone.

## What was built

- Tap a bus at a stop, pick "Remind Me 2, 5 or 10 min Before". One
  reminder at a time; a second replaces the first.
- A local notification ("Time to go") scheduled for the bus's time minus
  the chosen minutes, and a Live Activity counting down to the bus.
- No server. The app is the only thing that can read new predictions, so
  the reminder was only brought up to date while the app was open: on the
  30-second refresh, and when the rider came back to the app.
- The reminder was kept across launches, with the bus's last known time,
  whether its notification had been sent, and whether notifications were
  allowed when it was set.

## The limit that shaped everything

Without a server, nothing updates the reminder while the app is closed.
The notification fires at the time last scheduled, and the Live Activity
shows the last prediction it was given. A bus that slips ten minutes after
the rider locks their phone still reminds them at the old time.

What softened it:

- The Live Activity showed "Checked 8:41 PM", so a rider could see how old
  its time was.
- It counted down on its own (a timer the system draws), and showed "—"
  instead of a time once it was a minute past the bus, canceled, or stale.
- The app refreshed the moment it came back to the front.

A real fix needs something outside the phone to push updates: Live
Activity push tokens and a server that watches the trip. Decide that
first. Most of the cases below get easier, or move to the server, if one
exists.

## Cases with predictions

Each of these was a bug at some point.

1. **A later prediction moves the reminder.** Reschedule the notification
   only when its time or text changes; most refreshes change nothing.
2. **The bus speeds up past the reminder's time.** The reminder's time is
   already behind us: notify now, and exactly once. Mark it sent at the
   moment it is scheduled for "now", or the next refresh sends it again.
3. **Already sent is never sent again.** Once the reminder's time has
   passed, the phone has delivered it. Later refreshes that move the
   prediction must not schedule another, and must not remove the one about
   to sound. Two refreshes a moment apart could otherwise take away a
   notification a second before it fired.
4. **Compare with the clock, not with when the fetch was asked.** A
   notification can be delivered while a fetch is in flight. Judging
   "has it been sent?" by the fetch's start time misses that, and a second
   "Time to go" follows.
5. **A late bus, and the schedule's time.** A bus scheduled for 8:52 and
   predicted for 9:05 is the dangerous one. Anything that swaps the
   prediction for the scheduled time makes the bus look gone, or fires the
   reminder early:
   - **Real time can't be read once.** One failed fetch returns
     schedule-only rows. Treat the reminder's stop as not read and keep
     the last prediction. (An agency with no real-time feed at all is a
     different state, and is fine.)
   - **The bus is canceled after its scheduled time.** A canceled row
     carries the scheduled time. If "the bus has gone" is measured from
     that, the reminder ends silently before the rider is told. Measure
     from when it was last read as canceled.
   - **The feed drops this one trip's prediction** while real time is
     otherwise fine. The reminder falls back to the schedule, the same as
     the stop's list does. Left unsolved.
6. **A canceled bus.** Take away the pending "Time to go" and tell the
   rider in its place, at once ("Canceled · was 8:52 PM", then the route,
   headsign and stop). Say it once: remember that it was said, across
   launches, and forget that if the bus is un-canceled.
7. **The bus has gone.** End the reminder about a minute after the bus's
   time, and take its Live Activity and delivered notification with it.
8. **The bus is no longer listed.** Leave the reminder as it was; a trip
   can drop out of one response and come back.
9. **Which buses can be reminded about.** Not a canceled one. Only the
   choices still ahead: a bus 4 minutes away offers "2 min before" and
   nothing else, and a bus nearly here offers none.
10. **When the row was read, not when it was tapped.** If the agency can't
    be reached, the stop's list may be minutes old. "Checked" must carry
    the time the list was read.

## Cases with launches

11. **The reminder survives a relaunch**, with the same bus and times.
12. **After a relaunch, the app doesn't know what the phone has pending.**
    The last launch's notification may still be waiting. The first update
    after a launch must set or remove it whatever the in-memory state
    says. Otherwise a bus canceled while the app was closed keeps its old
    "Time to go".
13. **A launch with no reminder clears leftovers.** If the bus went while
    the app was closed, its Live Activity and delivered notification are
    still on the Lock Screen. Clear them at launch.
14. **Changing agency cancels the reminder.**

## Cases with permission

15. **Notifications are off.** Set the reminder anyway: the Live Activity
    still works. Say so on the reminder's card, with a link to Settings.
16. **Turned on later.** Ask again on each refresh while the reminder is
    silent, and schedule the notification once allowed.
17. **Turned off later** is not noticed. Left unsolved.
18. **The system's own prompts.** The first reminder asks to allow
    notifications; the first Live Activity asks on the Lock Screen whether
    to keep allowing them. Closing the first prompt makes the app active
    again, which starts a refresh in the middle of setting the reminder
    (see 20).

## Cases where two things happen at once

Setting, refreshing and canceling all wait on the system (scheduling a
notification, starting an activity). Each wait is a place for another of
them to run. These were the hardest to find.

19. **An older refresh finishing after a newer one** must not put older
    times back. Skip any result read before the reminder's "checked" time,
    and check again after every wait, not only on entry.
20. **A refresh during the wait in "set a new reminder"** updated the
    reminder, and the original call then saw "changed" and gave up before
    starting the Live Activity. Nothing later could start it. After the
    wait: same bus and same minutes means carry on, with the newer times.
21. **Only the rider's tap starts a Live Activity.** Refreshes update one
    that exists and never start one. Otherwise an activity the rider
    swiped away comes back, and two overlapping updates can start two.
22. **A cancel during the wait.** A notification being scheduled when the
    rider cancels can land after the cancel removed it. After the wait, if
    the reminder is gone, remove the notification again.
23. **Replacing a reminder.** Clear the old one's state before waiting on
    the system, so a refresh in between has nothing old to bring back.
24. **An ended activity can still be listed.** When looking for the
    reminder's activity to update, skip ones that are ended or dismissed.

Still open when the work stopped, all needing calls within milliseconds:

- A new reminder replacing one whose notification is mid-schedule.
- Two notification requests landing out of order, leaving the older time
  pending while the app shows the newer one.
- A cancel while the Live Activity is starting, leaving an activity with
  no reminder behind it until the next launch.

## What to do differently

- **One owner, one queue.** The logic lived in the map's model, and every
  refresh, tap and cancel reached the system directly. Cases 19 to 24 and
  the three open ones are all the same problem. Give reminders their own
  model, and send every change to the notification and the activity
  through one serial path that always applies the latest state. That
  removes the overlaps as a class instead of one at a time.
- **Never let the scheduled time stand in for a lost prediction** on a
  bus that has one (case 5).
- **Keep three facts apart:** the phone has delivered the reminder; the
  rider has been told of a cancellation; the phone has a notification
  pending. The bugs in cases 3, 6 and 12 came from inferring one from
  another.
- **Store facts, not words.** The reminder kept its status line as
  finished text ("8:52 PM · on time"), so it stayed in the old language
  after a language change. Keep the time and the status; format on show.
- **Inject the clock.** Every case above was testable only because "now"
  could be set in tests.

## Things learned about the system

- The notification's tap handler must tell iOS it is done on the main
  thread. The `async` form of the delegate method can't be put on the
  main actor under Swift 6 (its arguments aren't `Sendable`); the
  completion-handler form, calling the handler on the main queue, works.
- The notification delegate must be in place by the end of launch, or a
  tap that opens the app is lost.
- A local notification can't be scheduled for less than about a second
  away; clamp it.
- On the Lock Screen a Live Activity's default colours came out white on
  white. It was given a dark background and a dark colour scheme.
- A view's accessibility identifier on a container replaces the
  identifiers of the buttons inside it.
- Strings with a count ("Remind Me 5 min Before") need plural forms in
  every language.
- In UI tests, a notification on the Lock Screen is found by its text but
  doesn't take a tap as an element; tap its position instead.
- The Dynamic Island was never seen working in the simulator. Check it on
  a phone.

## How it was checked

A launch argument made the app's made-up demo buses use real
notifications and a real Live Activity, so a UI test could set a reminder
for a bus a few minutes off, go to the Lock Screen, wait for "Time to go",
tap it, and see the stop open. Worth rebuilding: the unit tests could not
have caught the white-on-white activity or the tap handler.
