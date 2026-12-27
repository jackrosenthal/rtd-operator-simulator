# On-board systems

The screens, sounds, fares, signs, and announcements on RTD vehicles, for
whoever draws the cab displays or plays the cab sounds.  Prices and validator
messages are in `assets/service/fares.toml`.  Announcement wording, sign
formats, and sign codes are in `assets/service/announcements.toml`.  Operating
procedure is in [bus-operations.md](bus-operations.md).

Each claim carries a tag:

- **RTD**: an RTD document or a photo of RTD equipment states or shows the fact.
- **Maker**: the manufacturer describes the product, and RTD's unit should
  match.
- **Elsewhere**: another agency's equipment or practice.
- **Inferred**: derived from the sources given.
- **Assumed**: a placeholder.  The game must not present the detail as real.

Bracketed page numbers, e.g., [A64][tb], refer to RTD's Trailblazer Operators
Guide of April 2025.  "Photo 165" is number 165 in
`~/.local/share/rtd-sim/sources/vehicle-photos`.  Meeting numbers are the IDs of RTD board and committee
meetings.  The guide prints in grayscale, and the terminal
screenshots date from 2012 to 2023.

## Confidence at a glance

| Device | Known for RTD | Open |
|---|---|---|
| INIT terminal | Layout, labels, flows, Home screen colors, and the reminder beep | Detour, navigation, and Settings screens |
| Validator | Model, mounting, placement, message list, screens before and after a good tap, and the beep | Screen and sounds for a rejected tap |
| Farebox | Maker, model, parts, keys, beeps, sign-on | Display text |
| Fares | All prices and rules | Which taps appear on the terminal |
| Bus signs | Maker, keypad, P/R messages, 260 codes, layouts, letterforms, and alternating pages in photos | Codes for each route, page time |
| Train signs | Colors, layouts, and wording in photos | Matrix sizes, codes |
| Bus announcements | Wording, order, triggers, and the stop request ding | Voice's name, distance before the stop |
| Rail announcements | Light rail wording and chime on the D Line | Other light rail stations, commuter rail wording |
| Radio | Procedure, codes, and tones on the terminal | Handset model |

## INIT operator terminal

The terminal is a touch screen by the operator's seat for sign-on, schedule
deviation, dispatch messages, fares, and pass printing.  RTD runs INIT's
COPILOTpc2 on-board computer with a TOUCHmon display.  **RTD** [A65][tb]  The
computer also drives the destination signs and stop announcements.  **RTD**
[A65][tb]

INIT won the contract in [2011][init2011] for about 1,000 buses and 170 light
rail vehicles.  A software support contract signed in 2022 runs 5 years, with 5
option years.  **RTD** ([meeting 3339, June 15, 2022][m3339])  RTD's 2026
capital plan sets aside $2.43 million to replace 300 CAD/AVL units.  **RTD**
([meeting 3857, November 11, 2025][m3857])  No contract award or new model was
found, so the game uses the TOUCHmon.

### Hardware

| Property | Value | Tag |
|---|---|---|
| Display | 8.4 in color TFT, 640x480 | Maker [TOUCHmon2][tm2] |
| Active area | 170.9 x 128.2 mm | Maker [TOUCHmon2][tm2] |
| Housing | 240 x 170 x 30 mm | Maker [TOUCHmon2][tm2] |
| Brightness | 700 cd/m2, automatic dimming | Maker [TOUCHmon2][tm2] |
| Speaker | 2 W amplifier | Maker [TOUCHmon2][tm2] |

RTD's guide says TOUCHmon.  Whether some buses have the newer TOUCHmon2 was
not established.

### Shared frame

Coordinates are in a 640x480 frame, scaled from the 2023 print screen on
[A72][tb].  Expect an error of about 4 px.  **Inferred**

```text
0          129   212    318   422    520      640
+----------+--+--+--+--+------+-----+------+--------+ 0
| 03/15/12 | 7| D| V| W| M12  | 101 |O13186|  L3¾   |
|  09:37a  |  |  |  |  |      |     |      |        |
+----------+--+--+--+--+------+-----+------+--------+ 30
|                                          |[Login ]|
|                                          |[ Home ]|
|             application area             |[Messag]|
|                 x 0-520                  |[SmartM]|
|                                          |[Settin]|
|  ------------- action row -------------  |[ PRTT ]|
+------------------------------------------+--------+ 480
```

Status bar, left to right.  **RTD** [A64][tb]

| Cell | x | Shows |
|---|---|---|
| Date and time | 0-129 | `03/15/12 09:37a` |
| Satellites | 132-151 | GPS satellite count, e.g., `7` |
| `D` | 153-172 | Data link: green when good, red in fallback |
| `V` | 174-193 | Voice radio: green when available, red when not |
| `W` | 195-214 | Present only in wireless LAN coverage |
| Message status | 217-321 | `M12`, `RTT`, `PRTT`, or `Single Call`: red when sent, green when dispatch receives the request |
| Route/block | 321-423 | `101` is route 1, block 01.  Also `120X 71` |
| Operator | 423-520 | `O13186`, or `O0` when logged off |
| Deviation | 520-640 | `L3¾` is 3¾ minutes late, and `E26¼` is 26¼ minutes early |

The deviation counts in quarter minutes, and the color of the box changes.
**RTD** [A64][tb]  The colors and thresholds were not found.

Navigation buttons span x 526-634, with a corner radius of about 10 px.
**Inferred** [A72][tb]

| Button | y | Note |
|---|---|---|
| Login | 50-111 | |
| Home | 120-181 | |
| Messages | 190-252 | Reads `4 New Messages!` with unread messages |
| SmartMedia | 262-321 | |
| Settings | 331-391 | |
| PRTT | 401-462 | Priority request to talk |

The action row holds up to four buttons at y 415-476: x 16-125, 142-251,
268-377, and 394-503.  Numeric keys are 59x58 px on a pitch of 66x65 px, with
centers at x 344, 410, and 476, and y 130, 194, 259, and 324.  **Inferred**
[A65-A66][tb]

Text is a bold sans serif, close to Arial Bold: about 28 px for titles, 24 px
for keys, and 17 px for buttons.  **Inferred** [A65-A72][tb]

### Colors

Photo 165 shows the Home screen of an RTD terminal in color, at an angle.  The
shades are approximate, because the photo's exposure is unknown.  The layout
matches the guide.

| Element | Use | Tag |
|---|---|---|
| Application background | `#A0D878`, light green | RTD, photo 165 |
| Buttons | `#5CB860`, darker green, black text | RTD, photo 165 |
| Panels for the stop, stop list, and directions | `#E0E0D8` | RTD, photo 165 |
| Navigation buttons | `#F6F0A8`, pale yellow | RTD, photo 165 |
| Navigation bar | Dark gray, with the current screen's button in gray | RTD, photo 165 |
| PRTT | Red-orange | RTD, photo 165 |
| Out Of Bus | Gray-brown | RTD, photo 165 |
| Deviation | Green when on time | RTD, photo 165.  Yellow for late, and red for early are Assumed |
| Bezel | Black, with a green "init" logo at the lower right | RTD, photo 165 |
| `<` and `<<` | Red | RTD [A65][tb] |
| PRINTER | Green | RTD [A70][tb] |
| Stop requested | Red | RTD [A64][tb] |
| Status cells | Green or red | RTD [A64][tb] |

Disabled buttons turn dark gray with gray text.  **RTD** [A65-A72][tb]

Words read in photo 165:

| Words | Confidence |
|---|---|
| `Login`, `Settings`, `PRTT` | High |
| `...eral Center Station` in the route banner | High |
| `Approaching Destination in ... mi` | High for the words.  The digits are unreadable |
| `... Post 1`, perhaps "Mile Post", as the next stop | Medium for "Post", low for the number |

### Operator ID

```text
+-----------------------------------------+--------+
| Operator ID              Vehicle No. 34 |[Login*]|
| Number: [________]        [1] [2] [3]   |[ Home ]|
| +---------------------+   [4] [5] [6]   |[Messag]|
| | WARNING - The navi- |   [7] [8] [9]   |[SmartM]|
| | gation system is... |   [<] [0] [<<]  |[Settin]|
| +---------------------+                 |        |
| [ RTT ] [ Login ] (Logoff) (Block Login)|[ PRTT ]|
+-----------------------------------------+--------+
   (x) = disabled     * = current screen
```

The warning reads: "WARNING - The navigation system is for operator assistance
only.  Operators should use directions found in the current Trailblazer and use
their best judgment with regard to conflicting navigation instructions."
**RTD** [A65][tb]

### Block Number and Block Login

```text
+--------------------------------+  +--------------------------------+
| Block Number                   |  |          Block Login           |
| Route: [______]   [1] [2] [3]  |  |                                |
| Block: [______]   [4] [5] [6]  |  | Is this route/block correct ?  |
| +---------------+ [7] [8] [9]  |  |                                |
| |Please wait for| [<] [0] [<<] |  |             1401               |
| |automatic ...  |              |  |                                |
| +---------------+              |  |                                |
| [OK] (Logoff) [Back]           |  | [Accept][Block Login][Operator |
|                                |  |                       Login]   |
+--------------------------------+  +--------------------------------+
```

The waiting text reads "Please wait for automatic route/block assignment!"
**RTD** [A65-A66][tb]

Log on.  **RTD** [A65-A66][tb]

1. Touch Login, enter the employee number, and touch Login.  RTD describes no
   PIN.
2. Confirm the name and number with Yes or No.
3. On Status Check, touch OK.  With errors, a System Log screen appears.
4. Wait for Block Login, and touch Accept when the route and block match.
   Otherwise touch Block Login, and type the route and block from the train
   card.
5. Choose the trip.  The trip closest to the current time is already selected.
6. The Home screen opens, and the destination sign follows the trip.

To log off, touch Login, and then Logoff.  The block usually logs off at the
end of the run.  **RTD** [A65-A66][tb]

### Home

```text
+-----------------------------------------+--------+
| 1 Lkwd Commons  1 via W 1st Ave         |        |
| +---------------------------+ +-------+ |[Login ]|
| |   Santa Fe Dr & 13th Ave  | | Stop  | |[Home *]|
| +---------------------------+ |request| |        |
| | o 09:38a Kalamath & 14th    +-------+ |[Messag]|
| |   Stout St & W Colfax Ave   (Alternate|        |
| |   09:40a Stout St & 16th     Route)   |[SmartM]|
| v   18th St & Champa St       (No Foot- |        |
| [Out Of]  +------+  643 ft =   notes)   |[Settin]|
| [ Bus  ]  |  /|  | [Audible Messages]   |        |
| [ RTT ]   | / |  | In 30 yd keep left   |[ PRTT ]|
|           +------+ then approaching ... |        |
+-----------------------------------------+--------+
```

| Element | x, y | Behavior |
|---|---|---|
| Route banner | 9-508, 35-94 | Route with destination, then route with `via` |
| Next stop | 27-395, 106-182 | Large colored text |
| Stop requested | 403-504, 108-179 | Red, present only after a request |
| Stop list | 27-395, 193-352 | Up to 4 stops, with a time only at timepoints |
| Dot | Left of a stop | Marks a connecting route.  Touch for details |
| Alternate Route | 403-508, 191-251 | Function not described |
| No Footnotes | 403-508, 258-320 | Function not described |
| Audible Messages | 403-508, 326-388 | Function not described |
| Distance | Right edge 399, 373 | Distance to the stop, with a minus sign after passing |
| Out Of Bus | 40-95, 359-409 | Tells dispatch the operator left the seat.  Touch again on return |
| Arrow | 135-253, 357-478 | White road, black arrow.  Touch for the navigation screen |
| Directions | 258-514, 390-475 | E.g., `In 30 yd keep left then approaching destination` |

Contents and behavior are **RTD** [A64][tb], and positions are **Inferred**
from the same picture.  The full stop names are `Kalamath St & W 14th Ave` and
`Stout St & 16th St`.

### Messages

```text
+-----------------------------------------+--------+
| [Read Messages]          [___________]  |[Login ]|
| +-------------------+ [^^] [1] [2] [3]  |[ Home ]|
| |>Emergencies ######|                   |[Messa*]|
| |>Mechanics         | [ ^] [4] [5] [6]  |        |
| |>Passengers        | [ v] [7] [8] [9]  |[SmartM]|
| |>Service           |                   |[Settin]|
| |>Driver            | [vv] [<] [0] [<<] |        |
| +-------------------+                   |        |
| [ RTT ]  [ OK ]  [ Send ]  [ Back ]     |[ PRTT ]|
+-----------------------------------------+--------+
```

The list has 8 rows.  The selected row is dark with white text, and sits on
the fourth row when the list opens.  **RTD** [A66-A67][tb]

| Menu | Messages |
|---|---|
| Emergencies | Supervisor Needed, 2 Stuck/Weather, Red Signal, 4 Accident w/Injury, 5 Accident w/out Injury, 28 Aggressive Pet, 99 Fare Dispute |
| Mechanics | 7 Mech Prob: Veh in Serv, 8 Mech Prob: Veh Out of Serv, 9 WC Lift Stuck Out |
| Passengers | 10 Full Bus (PAX Passed), 11 ADA PAX boarding, 12 ADA PAX passup, 13 PAX overload, 14 securement declined, 27 Securement Area Conflict |
| Service | In Service, Out of Service, 17 Detour/Traffic, 18 Late Over 15 Min, Exiting Yard, Entering Yard |
| Driver | 21 Fare Question, 22 No Relief Operator, 23 Driver Relief Made, 24 Hold Connecting Bus, Ack Receipt of Info, 26 Route/Schedule Info, 100 Fare Unpaid |

Choose a category and touch OK, choose a message and touch Send.  Typing the
code and touching Send works from any menu.  The Home screen returns, and `M12`
turns from red to green when dispatch receives message 12.  Codes 2, 7, 10, and
100 need no wait for a reply.  **RTD** [A66-A67][tb]

### Request to talk

- **RTT** asks for a routine call.  Touch RTT, and then Yes.  `RTT` shows red,
  and then green with an audible sound.
- **PRTT** asks for an urgent call.  Touch PRTT, and then Fire, Police, Medical,
  or Other Emergency.  The indicator and sound work the same way.
- When dispatch calls, the terminal makes one loud beep and shows `Single Call`
  in green.  Pick up the handset, hold the transmit button for 2 seconds, and
  give the bus number.

**RTD** [A67-A68][tb]  The PRTT screen's layout is not pictured, so four large
buttons in a 2x2 grid are **Assumed**.

The guide also describes a silent alarm.  This document leaves out how the
alarm works on purpose, and the game should too.

### Reminders

The terminal beeps when the bus should leave, every minute after that until the
bus leaves, and once more as the bus approaches the last stop of the trip.
**RTD** (the project owner, December 26, 2026)

The beep was measured in the owner's clip `init_beep.mp4`, which a phone
recorded across the cabin of a moving bus on October 10, 2024.  **RTD**

| Property | Value |
|---|---|
| Beeps | One |
| Pitch | 997.6 Hz, level to within 0.1 Hz |
| Partials | 3, 5, and 7 times the pitch, at -8, -14, and -22 dB: a square wave through a small speaker |
| Length | 0.72 s, within 0.02 s |
| Rise and fall | Too short to resolve, so under 20 ms.  The game uses 4 and 6 ms |

The clip does not show the screen, or how loud the beep is beside the terminal.
The rest is **Assumed**:

- The beep comes during layovers, at the first stop, and at timepoints which the
  bus reaches early.
- After a late arrival at the terminal, the first beep comes a minute later.
- The terminal stays silent during a hold, while the ramp is out or the bus
  kneels, until customers who need a seat sit, and with the engine off.
- The approach begins 300 m, or 20 seconds, before the last stop, where the
  voice names the stop.
- The screen shows only the deviation, which starts to count.
- Trains have no reminders.  No source says that theirs beep.

### Incoming messages

```text
+-----------------------------------------+--------+
|            Service Message              |(Login) |
| +-------------------------------------+ |(Home)  |
| |                                     | |(Messag)|
| |  06:16a Running hot, hold at next   | |(SmartM)|
| |  zone                               | |(Settin)|
| +-------------------------------------+ |        |
|                 [ OK ]                  |(Emerg.)|
+-----------------------------------------+--------+
```

A priority message sounds an alert, covers the screen, and blocks every other
control until the operator touches OK.  Other messages only change the Messages
button, and open with OK and Cancel, e.g., `07:07a Contact Base`.  Logging off
deletes the messages.  **RTD** [A69][tb]

### SmartMedia

```text
+-----------------------------------------+--------+
| +-------------------------------------+ |[Login ]|
| | Regional 07:38AM    FARE $ 4.50 120X| |        |
| +-------------------------------------+ |[ Home ]|
| Time   Transaction   Paid               |        |
| +------------------------------+  [^^]  |[Messag]|
| |07:15a STORED VALUE $4.25     |        |        |
| |07:05a COLLEGE      06/01/2015|  [ ^]  |[Smart*]|
| |07:04a FAILED       $0.00     |  [ v]  |        |
| |07:04a ECOPASS      01/01/2016|  [vv]  |[Settin]|
| +------------------------------+        |        |
| Status: connected                       |        |
| [ Fares ]     [ Printer ]               |[ PRTT ]|
+-----------------------------------------+--------+
```

The header spans x 11-520, y 34-106.  The table spans x 11-441, y 152-394, in 6
rows of 40 px.  **Inferred** [A70][tb]

The screen opens when the door opens near a stop.  Home returns after the door
closes and the bus pulls away.  **RTD** [A70][tb]  Rows carry a ribbon color:
green for valid, yellow for valid with possible operator action, and red for
not valid.  **RTD** [A100][tb]

These screenshots predate the Masabi validators of 2022.  The guide still says
the terminal tells the operator about a Discount, Youth, or LiVE card
([A101][tb]), so the game keeps the screen with 2026 fares.  **Inferred**

Fares opens the downgrade screen:

```text
+------------------------------------------+
| To Dispatch: [PRTT: Fare Dispute]        |
|              [Fare Unpaid]               |
|     +------------+-----------------+     |
| [^] |Change Fare |Local       LOC #| [^] |
| [v] |            |Regional    REG  | [v] |
|     |            |Airport     ARP  |     |
|     +------------+-----------------+     |
| [ OK ]     [ Back ]     [ Lock Fare ]    |
+------------------------------------------+
```

A chosen fare applies to the next tap.  Lock Fare keeps the fare until Unlock
Fare, e.g., after an airport bus leaves the airport.  **RTD** [A70, A85][tb]
RTD merged Local and Regional fares in 2024, so the game shows Local and
Airport.  **Inferred**

### Print screen

```text
+-----------------------------------------+--------+
| Route 1 Alameda Station  Day code       |[Login ]|
|                          (Nov-08-23): PM|[ Home ]|
|          Quantity: [1] [ + ] [ - ]      |        |
| [_____________________________________] |[Messag]|
| [3 3-hr ] [D3 3-hr] (       ) [Local/  ]|        |
| [ $2.75 ] [ $1.35 ]           [Regional]|(Smart*)|
| [D Day  ] [DD Day ] (       ) [Airport ]|        |
| [ $5.50 ] [ $2.70 ]           [Screen  ]|[Settin]|
| [Free Ride] (       ) (       )         |        |
| [Coupon   ]                             |[ PRTT ]|
| [Back] (Cancel    ) [Fare  ] [Fare   ]  |        |
|        (Ticket(s) ) [Unpaid] [Dispute]  |        |
+-----------------------------------------+--------+
```

| Element | x | y |
|---|---|---|
| Quantity value, `+`, `-` | 234-270, 280-338, 350-409 | 72-130 |
| Message field | 42-476 | 135-175 |
| Pass columns | 11-120, 140-249, 270-379 | |
| Pass rows | | 181-239, 251-310, 320-380 |
| Tabs | 399-499 | 181-231, 231-281 |

The Airport tab offers `A Day $10.00`, `3 -> A $7.25`, `D -> A $4.50`, and
`Free Ride Coupon`.  The two-letter day code changes at midnight, and reads
`XX` when the bus has lost contact.  **RTD** [A71-A72][tb]

### Pass and printer

The printer is a light gray box, about 0.20 m deep, 0.13 m wide, and 0.16 m
tall.  The front rounds over into the top, a lid behind a seam covers the roll,
and a button on top opens the lid.  **RTD** [A74][tb]

The operator touches the Print screen, and the customer takes the ticket off
the printer.  The operator does not tear off tickets or hand them over.

```text
+-----------------------------+--+
| 11:36AM    /\   Dec-31-24   |R |   R = wavy foil strip
|          EXPIRES            |T |       with RTD logos
| 3-HOUR PASS      ( 3  )     |D |
| NO AIRPORT       (HOUR)     |  |   8805  = bus
| Route 1               OT    |R |   21070 = operator
| 8805   21070                |T |   OT    = day code
+-----------------------------+--+
```

The printer screen, under Settings, has Unlock Paper Box (press and hold),
Realign Paper, Test Print, `Connection to printer: OK`, `Current status: Paper
Jam`, and Back.  The lid must open within 30 seconds.  A `Paper Running Low`
warning means the roll is near the end.  Operators print a test ticket during
the pre-trip, and issue the ticket to a customer who paid before a printer
failure.  **RTD** [A74-A75][tb]

Tickets come out of the seam on top, between the lid and the front: **A**.
The Operators Guide shows the print head at the edge of the lid, and tells
operators to pull an inch of paper over the edge of the paper box before they
close the lid.  The front is plain in every photo.

From the farebox toward the door, the validator, the printer, and a wide, low,
dark box stand in a row below the windshield, behind a grab rail:

| Bus | Front of the printer faces | Source |
| --- | --- | --- |
| Gillig | Aisle | Photos of 6234 and 6623 |
| MCI | Door, with the lid's side toward the aisle | Photos of 3611 |
| New Flyer | Aisle | **A**, as on the Gillig |

Gillig 6095 had the printer behind the farebox in photos posted in February
2024, which show no validator.

The game assumes these numbers:

| What | Value |
| --- | --- |
| Print time for each ticket | 1.1 s, after 0.5 s |
| Customer takes a ticket | 1.3 s, with the ticket off the printer after 0.6 s |
| Printer lost by the terminal | 25 minutes |
| New roll from a street supervisor | 15 minutes |

### Schedule rules that use the terminal

- Send message 18 when 15 minutes late and unable to recover.  **RTD**
  [A67][tb]
- Send RTT when leaving the next terminal more than 5 minutes late.  **RTD**
  [A66][tb]

## Validator

A validator reads bank cards, phones, MyRide cards, and barcodes.  RTD uses
Masabi's Justride Validator on [all fixed-route buses][discover] and at rail
stations.  **RTD**

```text
    .---------.
   /           \      black pill with a silver outline
  |  +-------+  |
  |  | color |  |     portrait screen
  |  | screen|  |
  |  +-------+  |
  |  +-------+  |
  |  |barcode|  |     square window, lit white, with a camera
  |  +-------+  |
  |  +-------+  |
  |  |  )))  |  |     contactless reader
  |  +-------+  |
  |   justride  |
   \           /
    '---------'
```

- **Shape and order of parts**: Masabi's [product photo][jrv] and
  [RTD's photo][tapphoto] agree.  **RTD**
- **Mount**: vertical, on a pole of 1¼ to 1½ in.  The pole needs 324 mm of
  straight length.  **Elsewhere** ([Duluth installation draft][jrvinst])
- **Volume**: 6 steps, set to 6 by default.  **Elsewhere** [Duluth][jrvinst]
- **At stations**: the validator sits on a slanted pedestal head, with a silver
  Select Fare button below.  The button switches between Local and Airport with
  an audible message.  **RTD** [Tap-n-Ride][tap]
- **On buses**: near the front door.  Customers ask the operator for the
  airport fare before tapping.  **RTD** [Tap-n-Ride][tap]

### Validator screens

```text
     idle              valid            invalid
 +-----------+     +-----------+     +-----------+
 | Scan your |     |   green   |     |    red    |
 | ticket    |     |   ( / )   |     |   ( X )   |
 | Local     |     |   Valid   |     | Not valid |
 |     |     |     |           |     |  <reason> |
 |     v     |     |           |     |           |
 +-----------+     +-----------+     +-----------+

     check
 +-----------+
 |  yellow   |
 |   ( ! )   |
 |   Check   |
 |Eligibility|
 |           |
 +-----------+
```

| Screen | Look | Tag |
|---|---|---|
| Idle | "Scan your ticket" in bold, "Local" in regular, and a down arrow.  White on a black LCD, which glows gray-green in dim light | RTD, photos 166, 211, and 217-219.  High confidence in every word |
| Not configured | "Scan Config Barcode", a barcode symbol, and a line for the IP address | RTD, photo 245.  High confidence in every word |
| Diagnostics | Small text on blue-gray, over the idle screen | RTD, photo 246.  The game invents the values |
| Valid | Full green screen, about `#1AC556`, check in a white ring, `Valid`, and no other words | RTD, [video][howto] at 1:30 and 2:13 |
| Check | Full yellow-green screen, about `#B4CC2C`, exclamation mark in a ring, `Check Eligibility`, all in dark gray | RTD, [video][howto] at 2:14 |
| Invalid | Full red screen, cross, reason | Assumed |

"Green means go, yellow means be prepared to show proof of eligibility", says
the video.  **RTD**

RTD says the validators give an [audio and visual response][abt] to each tap.
**RTD**  The owner's clip `TappingCard1.MOV`, from August 12, 2026, holds the
sound of two taps on bus 6614L.  Each tap makes one beep.  **RTD**

| Property | Value |
|---|---|
| Pitch | 2,435 Hz, within 4 Hz |
| Partials | None above the noise: 25 dB or more below the pitch, close to a pure tone |
| Length | 0.20 s |
| Rise and fall | Under 10 ms, and about 30 ms |

The clip does not show the screen.  Both customers walked on, so the taps were
probably valid.  **Inferred**  Two shorter beeps for `Check Eligibility`, and two
400 Hz beeps for a rejected tap, are **Assumed**.

`fares.toml` lists the 17 messages from [A101][tb].  RTD wrote the list for the
previous smart card readers, and repeats the list in the 2025 guide.

After a red light, ask the customer to tap again, and then to pay cash.  Never
force payment.  **RTD** [A100][tb]

## Farebox

The farebox takes coins and bills.  The board awarded the contract to GFI, now
Genfare, on [January 18, 2011][m2077] (meeting 2077), and the installation was
complete by [February 7, 2012][m1712] (meeting 1712).  **RTD**  The model is
the CENTSaBILL, by the label on bus 6095's farebox in [February 2024][barrier].
**RTD**  [visual-vehicles.md](visual-vehicles.md#farebox-and-door-area) describes
the shape and colors.

RTD's capital plan lists $13.3 million to replace the fareboxes.  **RTD**
([meeting 3857][m3857])  No award was found.

```text
      ____________
     /  bills coins \     entry slots on top
    |  clear | clear |
    |  coin  | bill  |    inspection areas
    |  area  | area  |
    |________|_______|
   / [keypad] [Dump]  \   LED display above the keys
  /____________________\
    |                |
    |   stainless    |
    |    pedestal    |
    |________________|
```

Keypad.  **RTD** [A77][tb]

```text
  [1 Full fare   ] [2 Day Pass  ] [3 Discount        ]
  [4 Wheelchairs ] [5 Bicycle   ] [6 Partial/Upgrade ]
  [7 Access-a-R. ] [8 N/A       ] [9 N/A             ]
  [* Output      ] [0 Hold/coin ] [# Input           ]
```

Other parts are the coin slot cover, card reader, bypass lever, coin dejam
button, fare display, and green Dump button.  **RTD** [A76][tb]

Sign on, with the bus running.  **RTD** [A76][tb]

1. Press `#`, and then `*`.  The farebox warbles.
2. Press `#`.  The display flashes for 1 second, and shows the last fare set.
   Enter 1 for the $2.75 local fare, or 3 for the $10 airport fare.
3. Press `#`, and enter the employee number.
4. Press `#`, and enter the route.
5. Press `#`, and enter the run.
6. Press `#`, and enter trip 1.
7. Press Dump.

Press `#` and `*` again at the end of each trip, at a relief, and before
leaving the bus.  **RTD** [A76-A77][tb]

| Event | Sound |
|---|---|
| `#` then `*` | Warble |
| Full fare recognized | Beep |
| More than the fare | 3 beeps, with the excess on the display |
| Day Pass key | Beep |

**RTD** [A76-A77][tb]  The display shows the amount deposited, and the
operator presses a key only for fares the farebox does not recognize.  When a
coin or bill receiver fails, call dispatch, and never collect fares by hand.
**RTD** [A75-A77][tb]

## Fares on December 22, 2026

| Product | Standard | Discount |
|---|---|---|
| 3-Hour Pass | $2.75 | $1.35 |
| Day Pass | $5.50 | $2.70 |
| Airport Day Pass | $10.00 | Included |
| Monthly Pass, with airport | $88.00 | $27.00 |
| 10-ride ticket book | $27.50 | $13.50 |
| Airport upgrade from 3-Hour | $7.25 | Included |
| Airport upgrade from Day | $4.50 | Included |

**RTD** [Fares][fares], [ticket books][books].  Prices took effect on January 1,
2024, and the board [voted against an increase for 2027][vote].

- **Discount**: age 65 and over, people with disabilities, Medicare, and LiVE.
  LiVE covers age 20 and over up to 250% of the federal poverty level.  **RTD**
  [Discounts][disc]
- **Free**: age 19 and under, active-duty military, police and firefighters,
  aides, and Access-a-Ride customers.  **RTD** [Discounts][disc],
  [A78, A89-A90][tb]
- **Capping**: tapping the same card, device, or MyRide account stops charging
  at the Day, Airport Day, or Monthly price.  A MyRide card and barcode cap
  separately.  **RTD** [Fares][fares]
- **Tap-n-Ride**: Visa and Mastercard since [November 25, 2025][taplaunch], and
  Discover since [October 12, 2026][discover].  One card or device per
  customer.  **RTD**
- **Passes**: a day pass ends at 2:59 a.m. the next morning.  A 3-Hour Pass
  cannot be upgraded to a Day Pass.  **RTD** [A83][tb]
- **Cash**: exact change.  **RTD** [Brochure][brochure]
- **Free buses**: the 16th Street FreeRide ([renamed in 2025][freeride]) and
  the Free MetroRide.
- **New Year's Eve**: rides are [free][nye] from 7 p.m. on December 31, 2026, to
  7 a.m. on January 1, 2027.

## Signs

### Destination signs

RTD uses Luminator signs.  **RTD** ([A108][tb], [2023 purchase][board])

| Sign | Look | Tag |
|---|---|---|
| Front | Amber, 16x160.  Route at left, then small capitals: `6 VIA E 6TH` | RTD, photos 200-244 |
| Curb side | Amber, 8x96.  Route in taller bold letters, then mixed case: `JUMP Lafayette PnR` | RTD, photo 200 |
| Rear | 16x48, route only.  Amber on most buses, and red-orange on [3925][prear].  The MetroRide shows `Free` over `MetroRide` | RTD |
| Dash | Amber, 12x40, in the lower curb-side corner of the windshield: `3`, `4`, `9`, `95`.  Probably the run or block | RTD for the look.  Inferred for the meaning |

Sizes are dot counts from photos.  Luminator's [Horizon
manual][horizon] lists 14x112 for front signs, 14x112 or 8x96 for side signs,
16x48 for rear signs, and 12x40 for dash signs.  **Maker**

Long names drop to one dot between letters on front signs (photo 203), and to
letters 4 dots wide on side signs (photo 200).  **RTD**

Buses alternate pages, with the route on each.  **RTD**

| First page | Second page | Photos |
|---|---|---|
| `FF1 DTWN BOULDER` | `FF1 ALL STATIONS` | 236, 237 |
| `AB1 DENVER AIRPORT` | `AB1 VIA BROADWAY` | 242-244 |
| `AL DENVER AIRPORT` | `AL VIA 287` | 287-292 |

- **Abbreviations**: `DTWN`, `PNR`, `STN`, `BFLD`, and `WASH`, e.g.,
  `JUMP LAFAYETTE PNR`, `FF3 US36 & BFLD`, and `17 10TH & WASH`.
- **Without a route**: `SPECIAL`, `BUS BRIDGE`, and `MALL SHUTTLE`.

**RTD** (photos)  GTFS headsigns with " via " split into the same two pages,
e.g., "Lakewood Commons via Mosier Pl".

### Train signs

| Sign | Look | Tag |
|---|---|---|
| Light rail, front | Amber capitals: `L LINE`, `UNION STATION`.  `NOT` at the right edge in one photo suggests that `NOT IN SERVICE` scrolls | RTD, photos.  Scrolling is Inferred |
| Light rail, windshield | Train number: `42` | RTD, photos |
| Light rail, side | Amber capitals in a window: `GOLDEN`, `FLORIDA` | RTD, photos |
| Light rail, inside | Red capitals: `L LINE` | RTD, photo 170 |
| Commuter rail, side | Amber mixed case, about 16x176, with a red RTD logo, 30x14 with a gap between R and T, at the right: `B Line` | RTD, photo 214 |
| Commuter rail, front | Two amber lines, `Union` over `Station`, with a red RTD logo at the lower right | RTD, photos |

### Sign keypad

The keypad overrides the sign.  RTD's guide pictures two models.  **RTD**
[A108][tb]

```text
 older                                  ODK4
 +----------------------------------+   +--------------------------+
 | 16x128 blue-green text display   |   | !  [amber sign preview]  |
 +----------------------------------+   |  [Menu]  [Run]  [Route]  |
 | [MENU] [SELECT] [MESSAGE TEXT]   |   |  [P/R]  [DestA]  [DestB] |
 | [ROUTE] [P/R] [DEST A] [DEST B]  |   +--------------------------+
 | [A][B][C][D][E][F]  [1][2][3] [E]|   | [] [] []  [] [] []       |
 |        [^]          [4][5][6] [N]|   | [1][2][3]  [^]           |
 |      [<] [>]        [7][8][9] [T]|   | [4][5][6] [<][>] [Enter] |
 |        [v]             [0]    [R]|   | [7][8][9]  [v]    [0]    |
 +----------------------------------+   +--------------------------+
```

The maker's ODK4 has a 4.3 in touch screen of 480x272.  **Maker** [ODK4
guide][odk4]  RTD's unit in photo 167 differs.  **RTD**

- **Screen**: about 4:3 and pale blue-white, with a yellow arc, an orange
  triangle with "!", and an amber preview of the front sign: `GS Federal Center
  Station`.
- **Soft keys**: six in teal, Menu, Run, Route, P/R, DestA, and DestB.
- **Keys**: round and blue digits, with Enter and the arrows in green.

High confidence in every word.  A red fire suppression panel sits beside the
keypad, with "System OK" and "FIRE" lights and an "Alarm Silence" button.
**RTD** (photo 167)

Operation, from the guide:

- **Destination**: press DEST A, type a 4-character code, and press ENTER.  The
  sign changes after about 5 seconds.  **RTD** [A105-A108][tb]
- **P/R message**: press P/R, a number, and ENTER.  The message alternates with
  the route, and 0 clears the message.  **RTD** [A108][tb]

| Code | Reading | Use |
|---|---|---|
| 0991 | Interline | |
| 0103 | Drop Off Only | Needs the dispatcher's permission |
| 0728 | Not In Service | |
| 098B, 098C, 0990, 098D | Platte, East Metro, Boulder, and Commerce City garages | Pull-in |
| 03DB | Sorry Bus Full | |

**RTD** [A105-A107][tb]  `announcements.toml` has all 260 codes.
[sign_codes.toml](../../assets/service/sign_codes.toml) has 359 codes for 115 routes,
and 77 for rail shuttles, from the [Trailblazer website](trailblazer-pages.md).

### Interior signs

A one-line amber LED sign on the front bulkhead shows the next stop with a plus
sign between the streets, e.g., `S Parker Rd+Florida Ave`.  Mall buses show the
same style, e.g., `15th St+Welton St`.  **RTD** ([cabin][pcabin], [mall
bus][pmall])  Articulated buses have a second sign at the joint.  **RTD**
([route 0 video][floyd], April 28, 2021)

A "Stop Requested" sign lights at the front after a customer pulls the yellow
cord or presses a strip or button.  **RTD** [How to ride][bushow]

## Announcements

### Buses

The automatic system started in [September 2013][asa].  Inside, the bus speaks
the name of the next stop.  When the front door opens, an outside speaker gives
the route, the destination, and two safety messages.

| When | Where | Words | Tag |
|---|---|---|---|
| Shortly before the stop | Inside, and on the sign | The stop, e.g., "Prince and Alamo", without "next stop" | **RTD** (the project owner, December 23, 2026; [RTD staff, October 2, 2013][nfb]) |
| A customer pulls the cord | Inside, and on the sign | "Stop requested", after a ding | **RTD** (the project owner's clip; [a rider, September 30, 2013][nfb]; [meeting 1225][m1225]) |
| Right after the name of a raised island stop | Inside | "Cross bike lane to reach sidewalk" | **RTD** (the project owner, December 26, 2026) |
| The door opens | Outside | "RTD.  Route JUMP.  Lafayette Park and Ride via Sir Galahad.  Please watch your step, surfaces may be slippery.  Attention passengers: strollers must be collapsed prior to boarding, thank you!" | **RTD** (the project owner, December 26, 2026; stroller line in [meeting 2350, September 8, 2015][m2350]) |
| The doors close on 16th Street | Inside | "Doors are closing" | **RTD** [A59][tb] |

- **Outside words**: The outside voice plays in the owner's clip
  `TappingCard1.MOV`, but too faintly under the engine to read, so the clip
  confirms neither the words nor their order.  The day was dry, and the owner
  heard the line about slippery surfaces, so the line is not only for winter.
- **Transfers**: The bus does not announce connecting routes.  RTD called the
  feature "still in the development process" in [January 2016][m2428], and was
  "evaluating the technologies necessary" in [July 2022][m3348].  RTD's
  undated [accessibility page][access] says that the bus announces "popular
  transfer locations", which may only mean that the bus names those stops.
- **Operator's part**: The Operators Guide says that operators must announce
  transfer points, connecting routes, Park-n-Rides, rail stations, stops
  downtown, and the end of the line.  Another passage limits the duty to when
  the equipment does not work.  **RTD** [A33-A34][tb]  The game does not count
  a missing transfer against the player while the system works.
- **Stop request**: One soft ding, and then "Stop requested", 1.1 seconds after
  the ding starts.  The ding is close to a pure tone of 2,048 Hz, within 1 Hz,
  with partials 20 dB or more below.  The level rises over about 0.08 s, and
  falls 80 dB per second from 0.11 s.  The ding is as loud as the voice.
  **RTD** (the project owner's clip `BusGettingOff.mp4`, August 12, 2026)
  The tone varies from vehicle to vehicle.  **RTD** (the project owner,
  December 26, 2026)  The game uses the one tone on every bus.  Trains and the
  Free MallRide take no stop requests.  **RTD** (the project owner)
- **Voice**: Text-to-speech.  RTD checked "stop text-to-speech generation" in
  [April 2013][m1157].  A rider heard "a clear voice, a little slow for my
  taste" ([September 30, 2013][nfb]).  Riders in the National Federation of the
  Blind helped RTD tune the pronunciation, cadence, and volume.  **RTD**
  ([meeting 1230, October 2013][m1230])
- **Stop names**: The owner's clip `204.MOV`, August 12, 2026, holds "Table Mesa
  and 40th Street", without a chime.  **RTD**  The feed calls the stop "Table
  Mesa Dr & 40th St".  The clip agrees with the owner's account of separate
  pieces: the pitch falls to the end of "Table Mesa", and starts over at
  "Street".

  | Piece | Seconds in the clip | Quiet before | Pitch |
  |---|---|---|---|
  | "Table Mesa" | 30.74 to 31.50 | | 209 Hz, falling to about 140 Hz |
  | "and" | 32.09 to 32.37 | 0.59 s | 181 to 170 Hz |
  | "40th" | 32.79 to 33.12 | 0.42 s | 176 to 162 Hz |
  | "Street" | 33.46 to 33.96 | 0.34 s, less the soft end of "40th" | 216 to 199 Hz |

  The game joins an intersection from the same pieces and pauses, with about
  0.27 s before "Street".  **Assumed**: the bus drops street types except after a
  number or a letter, from this name and "Prince and Alamo"; other stop names,
  each destination, and each fixed sentence are one piece; and sentences are
  about 0.4 s apart.
- **Voice in the clips**: A synthetic woman's voice, likely Acapela's Heather,
  joined from separate pieces.  **RTD** (the project owner, December 26, 2026)
  Heather is not proven.  Two speaker recognition models compared 39 public demos
  with "Table Mesa and 40th Street".  Heather and Nuance's Allison score highest,
  but no demo scores as high as a true match does.
- **Speech engine**: Unknown.  Acapela wrote that its voices are "already in use
  in" Denver ([May 2017][acametro]), and that Acapela is a provider of Initplan
  ([September 2014][acainno]), which was INIT's subsidiary ([INIT][initplan]).
  Neither page names RTD's buses, and "Denver" may mean another system.
- **Floating islands**: [island_stops.toml](../../assets/service/island_stops.toml)
  lists 33 raised islands, where the bike lane runs between the stop and the
  sidewalk.  The bus says "Cross bike lane to reach sidewalk" at raised islands
  only; elsewhere, the bus crosses the bike lane to reach the stop.
  **Recollection**, December 2026: "afaik, raised islands only"

  A second look at 148 stops beside protected bike lanes, in photos of 2022 and
  2025, found no more raised islands.  About 1,120 stops on streets with a
  painted bike lane were not checked from the air.  The game stays silent at the
  stops below.

  | Stop ids | Reason |
  |---|---|
  | 17752, 17753, and 23222 Lawrence | The island is painted, not raised |
  | 25840 Brighton & 36th; 17750 Larimer & 19th; 20522 Larimer & 21st; 17596 Potomac & Arkansas; 35571 and 35572 Chestnut & 28th; 10829 and 25465 30th & Colorado | The bike lane runs at the curb, without an island |
  | 21374 Market & 14th | The same, but an island was planned for the end of 2026: whether the island is built is unknown |
  | 12432, 12439, 12585, 12603, 12608, 17892, and 19179 Broadway in Boulder | Paint divides one path behind the stop |
  | 12346, 19694, 19819, 22807, and 22880 Baseline | Not in the city's plan for floating stops; the plan removes 12346, which trees hide in the images |
  | 35373 Brighton & 47th; 17756 Market & 16th; 10228 W 14th & Galapago; 26073 Central Park & Verbena | Whether there is an island is unknown: too small, or shaded |
  | 16962, 16964, 16966, 16967, 16970, 16972, and 17084 Wadsworth; 17169 Washington & 47th; 24426 Uvalda & Tulsa; 12922 Colfax & Krameria | Whether there is an island is unknown: under construction in the images |

- **Length**: RTD shortened the announcements in [August 2013][m1203] to finish
  before the next stop.
- **Strollers**: The line started in March 2014.  Auditors did not hear the
  message on four routes in June 2015 ([meeting 2350][m2350]), but staff
  confirmed the message in [July 2016][m2499], and a rider mentioned the
  message in [June 2026][m3955].
- **Rear exit**: "Please use the rear exit unless you need the ramp" followed
  the stop name during the pandemic.  **RTD** ([March 2021][m3165], [July
  2022][m3348])  No later mention was found, so the game leaves the line out.
- **Volume**: Outside volume drops two steps at night, and rises with street
  noise.  **RTD** ([meeting 1225][m1225])  Riders still report garbled sound
  and uneven volume ([September 2023][m3516]).
- **Spanish**: No Spanish announcement on a bus was found.  RTD staff discussed
  the idea in [July 2024][m3680].
- **Pre-emption**: Keying the PA microphone cuts an automatic announcement off.
  **RTD** [A34][tb]
- **Routes**: Every bus carries the announcements for all routes, and signing on
  selects the route.  **RTD** ([meeting 1225][m1225])

### Light rail

A chime and one announcement play 12 to 17 seconds before the train stops.  The
order is the station, sometimes a message, and the next stop.  **RTD** ([eight
videos of a southbound D Line train][dline], April 28, 2021, transcribed by
machine and measured)

> This is the Alameda Station.  You must have a valid ticket, transfer, or pass.
> Please remember to tap on your smart card, or validate your ticket.  Next
> stop, Broadway.

| Station | Message |
|---|---|
| Theatre District/Convention Center, Alameda | The ticket message above |
| Colfax at Auraria | "Please do not block the doors, and kindly move to the center of the train to make room for boarding passengers." |
| 10th & Osage | "Transfers can be made to other lines at this station.", and "Thank you for riding RTD Light Rail." |
| I-25 & Broadway, called "Broadway Station" | The transfer line, "Please be sure you have all your personal belongings", and the thanks |
| 16th & Stout, Evans, Englewood | No message |

- The chime plays C5 (522 Hz), and then F5 (699 Hz) 0.35 seconds later.  The
  words start 1.1 seconds after the chime.  **RTD** ([videos][dline])
- Karen Hutton recorded the voice in 2004.  **RTD** ([Denverite][denverite],
  read as a search excerpt)
- The doors close with "stand clear, the doors are closing".  **Inferred** from
  a [blog][chime] excerpt.
- The system starts by location, before and at each station, and plays through
  every car.  The train PA is separate.  **RTD** [Design criteria][lrt]
- Each car has 2 passenger intercoms.  **RTD** [Design criteria][lrt]
- The operator enters a route number on a control head to set the end and side
  signs.  **RTD** [Design criteria][lrt]

- On special trains, the signs read "Spec'l Service", and the train says "This
  train is in special service.  This is not a regular service train."
  Operators announce the stops, because only Siemens can change the messages.
  **Inferred** from a customer's account ([meeting 3890, January 6,
  2026][m3890])

The design criteria describe what RTD orders, so older cars may differ.

### Commuter rail

The A, B, and G Lines use a computer-generated voice.  RTD writes the script,
and the contractor builds the recording.  **RTD** ([9News, 2019][gline])  The
N Line's voice was not found.

Train doors open automatically, or with a green lighted button.  **RTD**
[Rail how-to][railhow]

### Cab displays

[vehicles.md](vehicles.md) describes the SD-160 console, screen, announcement
panel, and route and train panel.  **RTD** (photos 253-263)  The design
criteria call the last a train to wayside panel.  The meanings of N, C, R,
and `*` were not found.

No source shows a commuter rail cab screen.

## Radio

RTD's data messages and calls run through the INIT terminal, with a handset for
voice.  **RTD** [A65-A69][tb]  The radios are digital.  **RTD**
([INIT contract][init2011])

- Lifting the handset at a random time sends an RTT.  **RTD** [A64-A69][tb]
- In fallback, `D` turns red.  Pick up the handset, wait for clear air, hold the
  button for 2 seconds, and say "Bus 2101 in fallback".  Wait 5 seconds, and
  repeat.  **RTD** [A68][tb]
- Dispatchers can text one bus, a route, or a garage.  About four work at once
  during the day, with about 750 buses out.  A routine call took 2:28 to answer,
  and a priority call 0:53.  **RTD** [Dispatch article][dispatch]
- Start the engine at least every 20 minutes on layover to keep the radio on.
  **RTD** [A40][tb]

## Other cab devices

| Device | Finding | Tag |
|---|---|---|
| Cameras | All buses have cameras with [live view for security staff][cams].  Buses carry [8 to 10][cams9].  No operator action | RTD |
| Operator shield | On [all buses][shields] | RTD |
| Signal priority | [Central system][tsp] at 22 intersections, for late buses.  No operator action or cab indicator found | RTD |
| Rail routing | Light rail operators set train and route numbers on thumbwheels, and press buttons to call a switch or signal | RTD [Design criteria][lrt] |
| Event recorder | SmartDrive, on RTD-operated buses.  A unit on the windshield has cameras facing out and in.  A hard maneuver or a driver's button saves 15 seconds before and after.  [Meeting 1238, November 21, 2013][m1238] | RTD |
| Event recorder, contractors | DriveCam or SmartDrive.  [Meeting 1148, March 19, 2013][m1148] | RTD |
| Collision warning, blind spot warning | No evidence found | Leave out of the game |
| Headway display | No evidence found | Leave out of the game |

RTD still used SmartDrive video for safety reviews in [October 2025][m3886]
(meeting 3886).  Sounds and lights on the recorder were not found.

## How the game fills gaps

`crates/cabui` draws these from guesses.  All are **Assumed**.

| Device | Guesses |
|---|---|
| INIT terminal | Startup screens and delays; that the logon survives a stop of the engine; deviation thresholds and the late and early colors; detour, off-route, navigation, connection, and Settings screens; contents of the status check, System Log, and trip list; PRTT layout; day codes; radio route numbers for lettered routes |
| Validator | Screens for reading and rejected taps; sounds other than the beep for a valid tap; lights, times, and startup order; diagnostic values |
| Farebox | Display text and color |
| Sign controller | Menus, entry and loading panels; arrows to enter A to F; the note that INIT set the route |
| Bus signs | 3 seconds per page; two lines when a name does not fit; abbreviations not listed above; "Stop Requested" alternating with the next stop inside |
| Train signs | Light rail matrix sizes |
| Electric bus dash | Cluster and shift selector layouts |
| SD-160 screen | Warning tiles other than `DOORS!` and `DISC BRAKES APPL.`; the color bar as power and braking effort; pages behind the side keys; night colors; 25 seconds to start |
| SD-160 buttons | Which light, and when |
| SD-160 announcement panel | Screen text and key functions |
| SD-160 route and train panel | The keys N, C, R, and `*` send the route and train numbers, but the letters have no assigned meaning |
| Commuter rail | Every screen: train display, cab signals, and PTC |

Layouts from RTD's equipment are the INIT terminal, the idle and unconfigured
validator, the farebox keypad, the sign controller, all signs, and the SD-160
screen and buttons.  The validator's green and yellow screens follow RTD's
video.  The electric bus dash and commuter rail screens follow common industry
layouts.

## Not found

- The terminal's detour, off-route, navigation, passenger count, and Settings
  screens
- How a Masabi tap appears on the terminal
- Validator screens and sounds for a rejected tap, and the sound with
  `Check Eligibility`
- A photo of the operator's side of an RTD farebox.  [Commons][gfi] has one of a
  similar GFI farebox in Seattle
- The name of the bus voice, and how far before the stop the bus speaks
- Whether the bus ever reads street types and directions, e.g., "East Colfax
  Avenue"
- Special bus lines for the first or last stop, express segments, detours,
  coaches, or Flatiron Flyers
- Light rail messages away from the D Line's central stations, commuter rail
  station scripts, and N Line audio
- Sign codes for 23, 131, AB3, ATA, FMR, and PD, and train destination codes
- Exact sign matrix sizes, and page times
- Legends on the SD-160 announcement panel, meanings of N, C, R, and `*`, and ten
  of the twelve warning tiles
- Commuter rail cab screens

Only the owner's clips, RTD's video, and videos on Wikimedia Commons were heard,
so ride videos elsewhere remain unchecked.

## Records to request

| Record | Why the game needs the record |
|---|---|
| The COPILOTpc2 Operator's Guide, which [A69][tb] says the Training Department provides, in color | Deviation thresholds and colors, and the Settings, detour, navigation, and Alternate Route screens |
| Current screenshots or training slides for the SmartMedia and Print screens | Shows how Masabi taps appear, and the 2026 layout |
| The Justride Validator operator guide, with the list of screens, messages, and sounds | Rejected and airport fare screens, and tones other than for a valid tap |
| The CENTSaBILL farebox operator guide | Shape, display text, and beeps |
| The sign message file or a printout, with codes for 23, 131, AB3, ATA, FMR, and PD | Exact headsigns and page breaks |
| The specification for front, side, rear, dash, and interior signs by bus series | Matrix size, color, and page time |
| The stop announcement database for all bus routes, inside and outside, with trigger distances, interior sign text, and the rules for first stops, last stops, and detours | Exact wording and timing |
| The recorded bus announcements, the text-to-speech engine and voice, and reuse terms | Real voice |
| The bus safety messages, e.g., strollers and the rear exit, with the dates each was on | Which lines play today |
| The current plan for announcing route transfers | Whether, and when, buses will announce transfers |
| The outside speaker's volume settings, including the night hours | Loudness at the curb |
| The light rail and commuter rail announcement scripts by station, and audio, with reuse terms | Station, transfer, and door announcements |
| The light rail destination sign and route code list | Train signs and cab entry |
| The light rail and commuter rail operator display guides, without security sections | Accurate cab screens |
| A list of driver-assist equipment by bus series | Confirms whether to model collision or blind spot warnings |
| The scope of work and schedule for the CAD/AVL unit and farebox replacements in the 2026 capital plan | Shows whether, and when, the current devices change |
| The SmartDrive driver guide, limited to lights, sounds, and the manual button | Accurate recorder on the windshield |

[tb]: https://cdn.rtd-denver.com/image/upload/v1743795805/Trailblazer_-_Operators_Guide_vmybgg.pdf
[howto]: https://cdn.rtd-denver.com/video/upload/f_auto,q_auto/v1698944168/rtd_-_how_to_ride_-_english_-_final_1080p_nqtza8.mp4
[tm2]: https://www.initse.com/fileadmin/user_upload/Content/PDFs_not_linked/TOUCHmon2_en.pdf
[init2011]: https://www.metro-magazine.com/news/denver-rtd-chooses-init-its
[asa]: https://www.metro-magazine.com/news/denver-to-debut-init-vehicle-tracking-stop-announcements
[board]: https://cdn.rtd-denver.com/image/upload/v1706215236/Board_Briefing_Documents_-_January_2024_tjxvb0.pdf
[tsp]: https://www.initse.com/ende/news-resources/knowledge-database/press-releases/2024/init-and-denver-rtd-launch-central-traffic-signal-priority-tsp-project/
[abt]: https://cdn.rtd-denver.com/image/upload/v1697648961/Account_Based_Ticketing_MyRide_Presentation_Oct_2022_snxc3p.pdf
[jrv]: https://www.metro-magazine.com/news/masabi-launches-multi-format-transit-ticket-validator
[jrvinst]: https://www.duluthtransit.com/wp-content/uploads/2021/01/JRV-Installation-Work-Instruction-v0E-1.pdf
[tapphoto]: https://cdn.rtd-denver.com/image/upload/v1770918045/Tap-n-Ride_pdgbdg.jpg
[tap]: https://www.rtd-denver.com/fares-passes/tap-n-ride
[taplaunch]: https://www.rtd-denver.com/community/news/2025/rtd-introduces-tap-n-ride-for-convenient-fare-payment-on-the-go
[discover]: https://www.rtd-denver.com/community/news/2026/rtd-adds-discover-card-to-tap-n-ride-for-convenient-fare-payment
[barrier]: https://www.rtd-denver.com/community/news/2024/barrier-to-entry-new-operator-safety-shields-aim-to-keep-bus-operators-out-of-harm-s-way
[gfi]: https://commons.wikimedia.org/wiki/File:GFI_farebox_-_driver%27s_side.jpg
[fares]: https://www.rtd-denver.com/fares-passes/fares
[disc]: https://www.rtd-denver.com/fares-passes/fares/discounted-fares
[books]: https://www.rtd-denver.com/fares-passes/passes-and-ticket-books/ticket-books
[brochure]: https://cdn.rtd-denver.com/image/upload/v1758730715/How_to_Ride_Brochure_ozne1z.pdf
[vote]: https://www.denvergazette.com/?p=568567
[freeride]: https://www.9news.com/article/life/style/colorado-guide/rtd-free-bus-ride-16th-street-mall-renamed/73-eb6e951f-cbdd-41e4-8b49-69870a6c6c29
[nye]: https://www.yahoo.com/news/us/articles/denver-offers-free-rtd-rides-133117846.html
[horizon]: http://shop.pwt.ca/MANUALS/904057_Rev_U.pdf
[odk4]: https://www.manualslib.com/manual/1532687/Luminator-Odk4.html
[p6671]: https://commons.wikimedia.org/wiki/File:RTD_6671.jpg
[p3932]: https://commons.wikimedia.org/wiki/File:RTD_TheRide_bus_3932X,_route_27,_Englewood_Station.jpg
[p6020]: https://commons.wikimedia.org/wiki/File:RTD_TheRide_bus_6020,_route_0,_Englewood_Station.jpg
[prear]: https://commons.wikimedia.org/wiki/File:RTD_bus_3925X_rear,_Wadsworth_%26_Hampden_PNR.jpg
[pcabin]: https://commons.wikimedia.org/wiki/File:Dim_bus_cabin_showing_route_display_(54931496104).jpg
[pmall]: https://commons.wikimedia.org/wiki/File:MallRide_Bus_Interior_Denver_Colorado_2024.jpg
[bushow]: https://www.rtd-denver.com/how-to-ride/bus-rail-system/bus
[railhow]: https://www.rtd-denver.com/how-to-ride/bus-rail-system/rail
[access]: https://rtd-denver.com/how-to-ride/accessibility
[acametro]: https://www.acapela-group.com/news/public-transport-minnesotas-largest-operator-metro-transit-uses-acapela-voices-for-passenger-information-on-its-buses/
[acainno]: https://www.acapela-group.com/news/real-time-passenger-information-for-public-transport-acapela-group-reinforces-its-position-with-a-dedicated-organization-acapela-transport/
[initplan]: https://www.metro-magazine.com/news/init-companies-unify-to-meet-planning-scheduling-and-driver-management-needs
[nfb]: http://nfbnet.org/pipermail/colorado-talk_nfbnet.org/2014-February.txt.gz
[floyd]: https://commons.wikimedia.org/wiki/File:Broadway_And_Floyd_-_The_only_RTD_stop_w_And_delimiter.webm
[dline]: https://commons.wikimedia.org/wiki/File:SB_D_Line_announcing_and_ariving_at_10th_and_Osage.webm
[denverite]: https://denverite.com/2017/05/01/voice-rtd-rides-rtd-train-hear-voice-rtd/
[gline]: https://www.9news.com/article/news/gline/73-ab9e21c0-c398-45c3-a003-03c3105e1ea3
[chime]: https://medium.com/@DeniseDSLu/transit-chimes-tk-67d4543a52b5
[lrt]: https://cdn.rtd-denver.com/image/upload/v1739488151/2024_LRT_Design_Criteria_v43yhf.pdf
[dispatch]: https://www.rtd-denver.com/community/news/2021/current-bus-refresher-training-provides-operators-view-of-dispatch
[cams]: https://www.masstransitmag.com/safety-security/press-release/55127480/regional-transportation-district-rtd-denver-rtd-adds-live-look-in-equipment-in-case-of-an-emergency-situation-to-all-buses
[cams9]: https://www.9news.com/article/news/local/rtd-installs-live-cameras-buses-rider-driver-safety/73-a4026aec-986d-446b-8af0-6de9f9d2cc17
[m1148]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=1148
[m1157]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=1157
[m1203]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=1203
[m1225]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=1225
[m1230]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=1230
[m1238]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=1238
[m1712]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=1712
[m2077]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=2077
[m2350]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=2350
[m2428]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=2428
[m2499]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=2499
[m3165]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=3165
[m3339]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=3339
[m3348]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=3348
[m3516]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=3516
[m3680]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=3680
[m3857]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=3857
[m3886]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=3886
[m3890]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=3890
[m3955]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=3955
[shields]: https://www.denvergazette.com/2026/11/18/rtd-files-2027-safety-plan-with-state-regulators/
