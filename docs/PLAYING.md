# Playing RTD Operator Simulator

## Prerequisites

- 16 GB of memory
- 2 GB of disk space, and 1 GB for prepared textures
- One of these systems:

| System | Version | Graphics |
| --- | --- | --- |
| Linux, 64-bit Intel or AMD | Debian 13 or Fedora 45, with Wayland or X11 | A Vulkan driver |
| Windows, 64-bit Intel or AMD | 10 or 11 | A current driver from AMD, Intel, or NVIDIA |
| macOS, Apple Silicon or Intel | 11 or newer | Metal |

Debian 12 and Ubuntu 22.04 may work, but are untested with a real graphics
driver.

Nobody has run the game on Windows or on a Mac yet, only on Linux and under
Wine, so please [report](#reporting-a-problem) how the game does.

On Linux, install the Vulkan driver of the graphics card:

| System | AMD | Intel | NVIDIA |
| --- | --- | --- | --- |
| Arch | `vulkan-radeon` | `vulkan-intel` | `nvidia-utils` |
| Debian, Ubuntu | `mesa-vulkan-drivers` | `mesa-vulkan-drivers` | NVIDIA's driver, e.g., `nvidia-driver` |
| Fedora | `mesa-vulkan-drivers` | `mesa-vulkan-drivers` | `akmod-nvidia` |

Sound and controllers need `alsa-lib`, `dbus`, and `systemd-libs`, which nearly
every desktop has.  With PipeWire or PulseAudio, add `pipewire-alsa` or
`pulseaudio-alsa` when the game is silent.

## Installing

Download the file for your system from the
[releases](https://git.boj.ac/jrosenth/rtd-bus-driver-simulator/releases).

### Linux

```sh
chmod +x rtd-operator-simulator-*-linux-x86_64
./rtd-operator-simulator-*-linux-x86_64
```

### Windows

Open the `.exe` file.  The program is not signed, so Windows warns at the first
start: click **More info**, and then **Run anyway**.

Smart App Control, which some Windows 11 computers have on, blocks unsigned
programs without a choice.  The game starts only after you turn Smart App
Control off in the Windows Security app.

### macOS

1. Open the `.zip` file, and move "RTD Operator Simulator" to Applications.
2. Open the game.  Apple has not checked the program, so macOS refuses.  Close
   the message without moving the game to the Trash.
3. Open System Settings > Privacy & Security, scroll down, and click **Open
   Anyway**.
4. Click **Open** when the warning returns.  Later starts need no more steps.

## Starting

The first start prepares textures, which takes up to a minute, and then offers
the [training](#training).  "Scenarios" are good first trips, and "Pick a
Route" offers every trip of any day in the schedule.

## Training

"Learn to Drive" in the menu teaches the controls one at a time.  Pick a bus,
light rail, or commuter rail, and take the lessons in any order; the list
remembers which ones you finished.

The bus lessons happen in an empty parking lot:

| Lesson | What you practice |
| --- | --- |
| Look around the cab | The wheel, the pedals, the parking brake, and the mirrors |
| Go and stop | Selecting Drive, releasing the parking brake, and stopping smoothly |
| Steer | Weaving through cones, a right turn, and a left turn |
| Mirrors, signals, and backing | Changing lanes, and backing up a short way |
| Serve a bus stop | Pulling up to a curb, the kneeler, the door, the ramp, and pulling away |
| Get ready for service | Logging on, the destination sign, the farebox, and announcements |
| Your first trip | Driving route 24 to a stop, with riders and light traffic |

The light rail lessons happen on empty track of the W Line, and on Welton Street:

| Lesson | What you practice |
| --- | --- |
| Look around the cab | The handle, the reverser, the bell, and the door buttons |
| Go, coast, and stop | Moving the handle, and stopping between two posts |
| Bell, horn, and crossings | What each signal means, and crossing a street behind gates |
| Speed limits and signals | Slowing before a lower limit, and speeding up at a higher one |
| Drive in the street | The bar signals of downtown |
| Serve a station | The high block, the doors, and the bridge plate |
| Your first trip | Driving the W Line from Golden to the next station, with riders |

The commuter rail lessons happen on empty track of the A Line:

| Lesson | What you practice |
| --- | --- |
| Look around the cab | The handle, the reverser, the cab signal, and the horn |
| Go, coast, and stop | Reaching 79 mph, and braking half a mile ahead |
| Train control | Answering a warning, and going on after a penalty stop |
| Horn and crossings | The horn signal for crossings, and quiet zones |
| Serve a station | Stopping at the platform, the doors, and leaving on time |
| Your first trip | Driving the A Line from the airport to the next station, with riders |

Follow the one instruction at the top of the screen.  The keys on the screen
follow your settings, and change to the names of buttons and sticks when you use
a controller or a wheel.

- R starts the current part again, and Enter skips a step.
- Escape leads to the list of lessons, and out of the training.
- Mistakes have no effect on the career record.  In the lot, the bus stays below
  15 mph.  Most of the light rail lessons keep the train below 30 mph.

## Graphics

The first start chooses the quality: Medium for integrated graphics, and High
for a dedicated card.  With more than one graphics card, the game uses the
fastest.  Settings > Graphics changes the quality, the card, the resolution
scale, the frame rate limit, and full screen.

At Low and Medium, the resolution falls while the card is behind.  A resolution
scale in the settings stays fixed.

The city moves behind the menu.  On battery power, or while another window is in
front, the picture stands still.  To show a plain background instead, turn off
Settings > Graphics > Live background.

F9 shows the frame rate and what each frame costs.

### Benchmark

```sh
rtd-sim --benchmark
```

In this guide, `rtd-sim` stands for the file which you downloaded.  On a Mac,
use `"/Applications/RTD Operator Simulator.app/Contents/MacOS/rtd-sim"`.

The computer drives on Colfax, downtown, and in Boulder Canyon at each quality,
which takes about ten minutes.  Keep the window in front, and a laptop plugged
in.  Integrated graphics skip Ultra.  The report names the graphics card and
the resolution, and recommends a quality.  The report includes no names of
people or computers.

When a scene stops the game, the window opens again with the next scene.

## Controls

Every control can change under Settings > Controls.

### Keyboard

No control needs a number pad, a mouse wheel, or a middle button.

| Control | Key |
| --- | --- |
| Steer | A, D: tap for a small correction |
| Accelerator, or more power | W: hold for a smooth start, tap twice for full power |
| Brake, or less power | S: hold to stop smoothly, tap twice to stop hard |
| Coast (trains) | X |
| Reverse, Neutral, Drive | 1, 2, 3 |
| Parking brake | Space |
| Emergency brake | Backspace |
| Start or stop the engine | V |
| Front door, or right doors of a train | F |
| Rear door, or left doors of a train | G |
| Kneeler, ramp | K, J |
| Tire chains | 4 |
| Turn signals, hazard lights | Q, E, Z |
| Horn, bell | H, N |
| Wipers | P |
| Headlights, high beams, interior lights | L, B, I |
| Mirrors: left, right, interior | Comma, period, slash |
| Look around | Arrow keys, or hold the right mouse button |
| Look ahead | 0 |
| Zoom in, zoom out | =, -, or the mouse wheel |
| Steer with the mouse | M |
| Cameras | C, or F1 to F5 |
| Free camera up, down | ], [ |
| Riders, terminal, duties | R, Tab, O; in the training lot, R starts again |
| Greet, announce the stop | T, Y |
| Print a 3-hour, discount 3-hour, day, or airport day pass | 6, 7, 8, 9 |
| Leave the seat, or sit down | U |
| Skip a layover, a duty, or a step of the training | Enter |
| Let time pass quickly while parked | 5 |
| Let the computer drive | F10 |
| Display, frame times, screenshot | F8, F9, F12 |
| Pause | Escape |

On a train, open only the doors beside the platform.  Either door key closes the
doors again.

After the doors close, a bus stays interlocked until you press the brake.  The
switches in the cab also work with the pointer.

On foot, the driving keys walk, and F does what the prompt says, e.g., opens a
luggage bay.

### High blocks

A high block is the raised end of a light rail platform, where customers with
mobility devices, and those for whom steps are difficult, board at the front
door.  The operator lays a plate over the steps and the gap by hand.

1. Stop with the front door at the high block, open the doors, and set the
   parking brake.
2. Leave the seat with U, and press F to fold out the plate.
3. After the customers have crossed, press F to fold the plate away, and once
   more to go back to the cab.

A customer in a wheelchair on board asks for the plate before the station.  A
tone sounds, and "Bridge plate requested" appears beside the next stop.

### Transfers

A transfer is a 3-hour pass or a day pass from the printer on the dash.
Riders who pay with cash, a 10-ride ticket, or a coupon can have one.  Riders
who tap need no ticket.

1. Read the amount on the farebox, and listen: "Can I have a transfer, please?"
   Some riders wait without a word, and others walk on because they need no
   transfer.
2. Print the ticket which the fare paid for.  Press 6 to 9 for the common
   tickets, or use the terminal's Print screen.
   Press a key again for each further ticket of a group.
3. The customer takes the ticket off the printer.  Serve the next customer, or
   drive on.

| Farebox | Ticket |
| --- | --- |
| $2.75, or a 10-ride ticket | 3-hour pass |
| $1.35 | Discount 3-hour pass |
| $5.50 | Day pass |
| $2.70 | Discount day pass, on the Print screen |
| $10 | Airport day pass |
| $7.25 or $4.50, with an earlier pass | Upgrade, on the Airport tab |
| Coupon | Free Ride Coupon, on the Print screen |

A customer with the wrong ticket says so, and gives the ticket back.  Touch
**Cancel Ticket(s)**, and print another.  To refuse a ticket to somebody who
did not pay, open the terminal, and click **No ticket**.

The terminal warns when the paper runs low.  Park, open Settings and Printer,
and hold **Unlock Paper Box**.  Then click through the steps below the screen.
When the paper jams or the terminal loses the printer, click **Tell dispatch**,
and tell riders that the printer is down.  One rider who already paid can have
the test ticket from the pre-trip inspection.

To leave the work to the computer, turn on **Transfers** in the settings.  The
computer takes as long as a person.

### Luggage

On a coach, the operator loads and unloads the bays, and customers never do.
Customers set their bags down beside a bay, and go back to their places in
line.

1. Set the parking brake, open the front door, and leave the seat with U.
2. Walk to the front door, and press F to close the entrance.
3. Open a bay, and press F once for each bag.  The prompt names the bag and the
   stop where the customer gets off.  Use one bay for the first stops and the
   other for the last, so that no bag buries another.
4. When more customers wait than seats remain, count the line first.  Customers
   past the last seat say whether they are willing to stand.
5. Close the bays, look along the sidewalk, open the entrance, and sit down.

When customers get off, hand over their bags the same way.  Call dispatch about
a bag which nobody claims.  To leave the work to the computer, turn on
**Baggage** in the settings.

Some customers offer a tip.  RTD's Operators Guide says to decline politely (F).
You may accept (G) after extra effort, e.g., many heavy bags.

Customers load their bicycles themselves.  When the front rack is full, stand
by an open bay while the customer lays the bicycle inside, or keep the bays shut
to refuse.

### Controller

| Control | Input |
| --- | --- |
| Steer | Left stick |
| Accelerator, brake | Right trigger, left trigger |
| Look around | Right stick |
| Front door, rear door | A, B; on a train, right doors, left doors |
| Riders | X |
| Horn | Y |
| Turn signals | Left bumper, right bumper |
| Drive | D-pad up |
| Parking brake | D-pad down |
| Kneeler, ramp | D-pad left, D-pad right |
| Interior mirror | Press the left stick |
| Next camera | Press the right stick |
| Terminal | Select, and then the D-pad and A |
| Pause | Start |

On a train, the triggers move the master controller, the right bumper returns
the controller to coast, the left bumper sets the emergency brake, and D-pad
left rings the bell.  Menus need the pointer,
and the remaining controls stay on the keyboard until you assign buttons.

### Wheel and pedals

Wheels differ too much for defaults, so assign the parts once:

1. Connect the wheel, and open Settings > Controls, which names the devices
   found.
2. Select "Steering", and turn the wheel to the right as far as it goes.
3. Select "Accelerator pedal", and press the pedal to the floor.  Repeat for
   the brake.
4. Set "Steering curve" to 1 and "Dead zone" to 0.
5. Select a command, e.g., "Left turn signal", and press a button on the wheel.

Pedals on a separate plug work when the device has a button and two axes.
The game sends no force feedback.

## Updating

Replace the old file with the new one.

Settings, the career record, and the shift in progress stay in the settings
folder.  You can delete the prepared textures at any time.

| System | Settings | Prepared textures |
| --- | --- | --- |
| Linux | `~/.config/rtd-sim` | `~/.cache/rtd-sim` |
| Windows | `%APPDATA%\rtd-sim` | `%LOCALAPPDATA%\rtd-sim` |
| macOS | `~/Library/Application Support/rtd-sim` | `~/Library/Caches/rtd-sim` |

## Troubleshooting

| Problem | What to try |
| --- | --- |
| "No Vulkan driver" in the terminal, or "the processor draws, slowly" on the first screen | Install the driver from [Prerequisites](#prerequisites), and restart the computer |
| The window stays black, flickers, or has the wrong size on Wayland | `WAYLAND_DISPLAY= rtd-sim` uses X11, which needs `xorg-xwayland` |
| The wrong graphics card | Settings > Graphics, or `DRI_PRIME=1 rtd-sim` |
| Text and buttons are too small or too large | "Text size" in Settings |
| Low frame rate | A lower quality, or a resolution scale of 50% |
| No sound | Add `pipewire-alsa` or `pulseaudio-alsa` |
| Windows shows no window | Install the newest graphics driver, and look at the end of `%APPDATA%\rtd-sim\rtd-sim.log` |
| Settings which stop the game from starting | Rename the [settings folder](#updating) |

## Known problems

- At some junctions, cars block each other, and a trip runs late.
- Some bus stops and poles stand in the wrong place, and the ground has a few
  holes.
- Trains have fewer rules and duties than buses.

## Reporting a problem

Send the output of `rtd-sim --version`, and these files from the
[settings folder](#updating):

- `rtd-sim.log` describes the last run: the computer, the settings, the frame
  rate every 30 seconds, and any crash.  `rtd-sim.old.log` is from the run
  before.
- `screenshots` has the pictures from F12.
- `benchmark-*.txt` are the reports of the benchmark.

`rtd-sim --log debug` writes a more detailed log.
