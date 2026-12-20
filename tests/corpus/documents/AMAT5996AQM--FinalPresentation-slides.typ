#import "@preview/touying:0.6.1": *
#import "@preview/touying-simpl-hkustgz:0.1.2": *
#import "@preview/cetz:0.4.0": canvas, draw, tree
#import "@preview/cetz-plot:0.1.2": plot
#import "graph.typ": show-grid-graph, grid-graph-locations, show-graph, spring-layout, show-udg-graph, udg-graph, random-regular-graph
#import "images/mixmode.typ": mixmode, mixmode_tree, mixmode-bb
#import "@preview/pinit:0.2.2": *
#import "@preview/ctheorems:1.1.3": *
#import "diagbox.typ": *
#import "characters.typ": *

// Theorems configuration by ctheorems
#show: thmrules.with(qed-symbol: $square$)

#let theorem = thmbox("theorem", "Theorem", stroke: black).with(numbering: none)
#let corollary = thmplain(
  "corollary",
  "Corollary",
  base: "theorem",
  titlefmt: strong
)

#let definition = thmbox("definition", "Definition", inset: (x: 1.2em, top: 1em)).with(numbering: none)
#let example = thmplain("example", "Example").with(numbering: none)
#let proof = thmproof("proof", "Proof")
#let hd(name) = table.cell(text(10pt)[#name], fill: green.lighten(50%))
#let s(name) = table.cell(text(10pt)[#name])

#let globalvars = state("t", 0)
#let timecounter(minutes) = [
  #globalvars.update(t => t + minutes)
  #place(dx: 100%, dy: 0%, align(right, text(16pt, red)[#context globalvars.get()min]))
]
#let clip(image, top: 0pt, bottom: 0pt, left: 0pt, right: 0pt) = {
  box(clip: true, image, inset: (top: -top, right: -right, left: -left, bottom: -bottom))
}
#set cite(style: "apa")

#let ket(x) = $|#x angle.r$

#let tensor(location, name, label) = {
  import draw: *
  circle(location, radius: 13pt, name: name)
  content((), text(black, label))
}

#let labelnode(loc, label) = {
  import draw: *
  content(loc, [$#label$], align: center, fill:white, frame:"rect", padding:0.12, stroke: none, name: label)
}
#let codebox(txt, width: auto, size: 14pt) = {
  box(inset: 10pt, stroke: blue.lighten(70%), radius:4pt, fill: blue.transparentize(90%), text(size, txt), width: width)
}

#let strokered(loc, radius) = {
  import draw: *
  circle(loc, radius: radius, stroke: (paint: red, thickness: 2pt))
}
#let fillgray(loc, radius) = {
  import draw: *
  circle(loc, radius: radius, fill:gray)
}
#let fillblack(loc, radius) = {
  import draw: *
  circle(loc, radius: radius, fill:black)
}

#let demograph(colors, fontsize: 14pt) = {
  import draw: *
  circle((0, 0.5), radius:(4, 4), stroke: black, fill: green.lighten(50%))
  circle((-0.3, 1), radius:(3, 2.5), stroke: none, fill: white)
  let dx = 2.0
  let dy = 1.5
  for ((loc, name), color) in (((-dx, 0), "a"), ((-dx/2, 1.8*dy), "b"), ((dx/1.3, -dy/5), "c"), ((0, 0), "d"), ((-dx/2, dy), "e")).zip(colors) {
    circle(loc, radius:0.4, name: name, stroke: black, fill: color)
    content(loc, text(fontsize, name))
  }
  for (a, b) in (("a", "d"), ("a", "e"), ("b", "e"), ("c", "d"), ("d", "e")) {
    line(a, b)
  }
  line("a", (rel: (-1, -1), to: "a"))
  line("c", (rel: (1, -1), to: "c"))
  line("b", (rel: (0, 1), to: "b"))
  content((dx/2, 1), [$R$])
  content((0, -2.5), [$G$])
}

#let decision(a, token, size: 1) = {
  import draw: *
  let color = if token < 0 {red} else {white}
  rect((a.at(0) - size / 2, a.at(1) - size / 2), (a.at(0) + size / 2, a.at(1) + size / 2), radius: 3pt, fill:color)
  if calc.abs(token) == 1 {
    content(a, text(14pt)[$1$])
  } else if calc.abs(token) == 2 {
    content(a, text(14pt)[$0$])
  } else if calc.abs(token) == 0 {
    content(a, text(14pt)[])
  }
}
#let decision_sequence(a, tokens, size: 1) = {
  import draw: *
  for (k, token) in tokens.enumerate() {
    decision((a.at(0) + k * size, a.at(1)), token, size: size)
  }
}

#let main-diagram() = {
  import draw: *
  content((0, -2), box(text(15pt)[Check some variables, get oracle: $cal(S)$], stroke: black, inset: 10pt), name: "select")
  content((0, -4), box(text(15pt)[Generate branching rules: $cal(D)$], stroke: black, inset: 10pt), name: "rules")
  content((0, -6), box(text(15pt)[Try each branch], stroke: black, inset: 10pt), name: "branching")

  let ps_1 = (0, -7.5)
  let ps_2 = (0, -9.5)
  let ps_3 = (-3, -8.5)
  let ps_4 = (3, -8.5)

  line(ps_1, ps_3, ps_2, ps_4, close: true)

  content((0, -8.5), text(15pt)[More variables?], stroke: black, inset: 10pt)

  let point_1 = (6, -8.5)
  let point_2 = (6, -2)
  let point_start = (0, 0.0)
  let point_end = (0, -11.0)
  line("select", "rules", mark: (end: "straight"))
  line("rules", "branching", mark: (end: "straight"))
  line(ps_4, point_1, point_2, "select.east", mark: (end: "straight"))
  line(point_start, "select", mark: (end: "straight"))
  line("branching", ps_1, mark: (end: "straight"))
  line(ps_2, point_end, mark: (end: "straight"))
  content((4, -8), text(15pt)[Yes])
  content((-0.5, -10), text(15pt)[No])
}

#show: hkustgz-theme.with(
  config-info(
    title: [Spin Correlations and Bell inequality],
    subtitle: [AMAT 5996],
    author: [Qingyun Qian],
    date: datetime.today(),
    institution: [HKUST(GZ) - FUNH - Advanced Materials Thrust],
  ),
)

#title-slide()
// #outline-slide()

= EPR Paradox

== 2022 Nobel Prize in Physics

#align(center, grid(
  columns: (2fr, 1fr),
  gutter: 20pt,
  figure(image("images/Course/2022Nobel.png", width: 100%)),
  align(horizon, grid(
    rows: 2,
    gutter: 20pt,
    figure(image("images/Course/NobelPrize.png", width: 80%)),
    [in 2022, Nobel Prize was awarded to Alain Aspect, John Clauser, and Anton Zeilinger for their experiments on Bell inequality.]
  ))
))
== Background: The Great Debate

#grid(
  columns: (1.5fr, 1fr),
  gutter: 10pt,
  [
    The story begins at the 1927 Solvay Conference

    *Niels Bohr and the Copenhagen Interpretation*
    - Argued that quantum mechanics was complete.
    - Reality at the quantum level is inherently probabilistic.
    - A particle's properties are not defined until they are measured.
    
    *Albert Einstein's Counterargument*
    - Objective reality independent of observation.
    - Famously declared, *"God does not play dice"* believing the probabilistic nature of quantum mechanics pointed to an underlying, yet undiscovered, deterministic reality.
  ],
  align(center + horizon, image("images/Course/Debate.png", width: 110%))
)
== EPR Paradox

#align(center, image("images/Course/Einstein.png", width: 60%))
The EPR paradox @einstein1935can was proposed in 1935 by Einstein, Podolsky, and Rosen to argue that quantum mechanics is not a complete description of physical reality.
\ Core question:
Can a physical theory be both
- complete
- compatible with locality (no instantaneous influences at a distance)?
== EPR Paradox (1935) Classical picture

#align(center, image("images/Course/EPR1.png", width: 80%))

1. If we measure the position of particle $A(x_A)$, we instantly know the position of particle $B(x_B)$ with certainty. Since we didn't disturb B (locality), its position must have been a real, pre-existing property.

2. Alternatively, if we measure the momentum of particle $A(p_A)$, we instantly know the momentum of particle $B(p_B)$. Therefore, its momentum must also have been a real, pre-existing property.

Conclusion:
Since QM (Uncertainty Principle) forbids this, EPR concluded the theory must be incomplete.

== Bohm reframed the paradox

#align(center, image("images/Course/Singlet.png", width: 80%))

*Preparation*: Two spin-$1 / 2$ particles are created in a "singlet state," $|Psi^{-}angle.r=frac(1, sqrt(2))(|arrow.t arrow.b angle.r-|arrow.b arrow.t angle.r)$. Their total spin is zero, meaning their individual spins are always perfectly anti-correlated.

*Measurement*: Alice measures the spin of her particle along any chosen axis (e.g., the z-axis). If she measures spin-up, she knows with $100 \%$ certainty that Bob, measuring along the same axis, will find spin-down.

== Hidden Variable Theory
- *Hidden Variables*: The measurement outcome is deterministic but determined by a hidden parameter $lambda$. $lambda$ follows a probability distribution $rho(lambda)$ such that $integral rho(lambda) d lambda=1$.

- *The State*: Consider a pair of particles in a singlet state (entangled):
  $ |psi angle.r=1/sqrt(2)(|arrow.t angle.r_A |arrow.b angle.r_B - |arrow.b angle.r_A |arrow.t angle.r_B) $

- *Perfect Anti-correlation*: Due to the properties of the singlet state, if Alice measures along $bold(a)$ and Bob along $bold(b)$, and if $bold(a)=bold(b)$:
  $ A(bold(a), lambda) B(bold(a), lambda)=-1 $
  #align(center, box(stroke: black, inset: 10pt, [
  This implies $A(bold(a), lambda)=-B(bold(a), lambda)$.
])) 



== Spin Correlation
- *Assumptions (LHV)*:
1. *Realism*: The measurement outcomes $A$ and $B$ are determined by the local setting ($bold(a)$ or $bold(b)$) and the hidden variable $lambda$. The outcomes are definite values: $A(bold(a), lambda) = plus.minus 1$ and $B(bold(b), lambda) = plus.minus 1$.
2. *Locality*: Alice's result $A$ does not depend on Bob's setting $bold(b)$, and Bob's result $B$ does not depend on Alice's setting $bold(a)$.


#align(center, image("images/Course/Correlation.png", width: 80%))

== Spin Correlation

For two particles in the singlet state $|Psi^(-)angle.r$, the quantum mechanical correlation $E(bold(a), bold(b))_("QM")$ is the expectation value of the product of the spin measurement operators:

$ E(bold(a), bold(b))_("QM") = angle.l Psi^(-) | (bold(a) dot bold(sigma)_1) times.circle (bold(b) dot bold(sigma)_2) | Psi^(-) angle.r $

#grid(columns: 2, gutter: 20pt,
  [
    Where $bold(a)$ and $bold(b)$ are the measurement direction vectors and $bold(sigma)$ is the vector of Pauli matrices. Due to the properties of the singlet state, this calculation simplifies dramatically *(left for homework)*. 
  ],
  align(center + horizon, image("images/Course/SingleCor.png", width: 70%))
) 



= Bell inequality

== Bell's Theorem

#grid(
  columns: (1fr, 1.5fr),
  gutter: 20pt,
  align(center + horizon, image("images/Course/Bell.png", width: 85%)),
  align(horizon)[
    For nearly 30 years, the debate remained largely philosophical. In 1964, John S. Bell demonstrated a profound theorem.

    *Bell's Theorem:* Any theory based on the principles of local realism (i.e., any local hidden variable theory) necessarily imposes a mathematical upper limit on the statistical correlations between measurements on separated particles.@bell1964einstein

  ]
)

== Bell's Theorem 

He then showed that quantum mechanics, for certain entangled states, predicts correlations that exceed this classical limit.@bell1964einstein

This created a direct, experimentally falsifiable conflict between two worldviews:

#align(center, image("images/Course/Bell2.png", width: 80%))

== Mathematical Derivation
The correlation function is the average over the hidden variables:
$ P(bold(a), bold(b))=integral d lambda rho(lambda) A(bold(a), lambda) B(bold(b), lambda) $
Consider three measurement settings $bold(a), bold(b), bold(c)$. We examine the difference:
$ |P(bold(a), bold(b))-P(bold(a), bold(c))|=|integral d lambda rho(lambda)[A(bold(a), lambda) B(bold(b), lambda)-A(bold(a), lambda) B(bold(c), lambda)]| $
*Key Substitution*: Since $B(b,lambda)=-A(b,lambda)$  and $A(b,lambda)^2=1$ :
$ "Integral" = A(a,lambda) B(b,lambda) [1 - A(b,lambda) B(c,lambda)] $

Taking the absolute value:
$ "Diff" &<= integral d lambda rho(lambda)|A(a,lambda) B(b, lambda)| dot |1+A(b, lambda) B(c, lambda)| \
&= integral d lambda rho(lambda)[1+A(b, lambda) B(c, lambda)] $
(Using $|A(a,lambda) B(b,lambda)|=1$ ).

*Result (Bell Inequality)*:
$ |P(bold(a), bold(b))-P(bold(a), bold(c))| <= 1+P(bold(b), bold(c)) $


== QM Violation
Using the correlation for the singlet state is $P_("QM")(bold(a), bold(b))=-cos(theta_(a b))$. Substituting this into Bell's inequality:
$ |cos(theta_(a b)) - cos(theta_(a c))| <= 1 - cos(theta_(b c)) $

*Example*: If the vectors are coplanar with $theta_(a b)=pi / 3, theta_(b c)=pi / 3$, and $theta_(a c)=2 pi / 3$ :

- LHS: $|0.5 - (-0.5)| = 1$

- RHS: $1 - 0.5 = 0.5$== Quantum Strategy

- $1 <= 0.5$ is *False*. 


= CHSH inequality

== Motivation

The original Bell inequality relies on perfect anti-correlation ( $P(bold(a), bold(a))=-1$ ). In real experiments:

1. Detectors may fail (outcome $=0$ ).

2. States may not be pure singlets. Therefore, we relax the condition to simply:
$ -1 <= A(a, lambda) B(b, lambda) <= 1 $
(Equivalently $|A| <= 1,|B| <= 1$ ).


== CHSH Inequality Derivation

Let $bold(a), bold(d)$ be Alice's settings and $bold(b), bold(c)$ be Bob's settings. \ Consider the difference $P(bold(a), bold(b)) - P(bold(a), bold(c))$. We can insert terms involving $bold(d)$ to factorize:
$ P(bold(a), bold(b)) - P(bold(a), bold(c)) = integral d lambda rho(lambda) A(bold(a)) B(bold(b)) [1 plus.minus A(bold(d)) B(bold(c))] - integral d lambda rho(lambda) A(bold(a)) B(bold(c)) [1 plus.minus A(bold(d)) B(bold(b))] $

Taking absolute values and using $|A|, |B| <= 1$:
$ |P(bold(a), bold(b)) - P(bold(a), bold(c))| &<= integral d lambda rho(lambda) [1 plus.minus A(bold(d)) B(bold(c))] + integral d lambda rho(lambda) [1 plus.minus A(bold(d)) B(bold(b))] \
&= 2 plus.minus [P(bold(d), bold(c)) + P(bold(d), bold(b))] $

Rearranging gives the *CHSH Inequality* @clauser1969proposed:
$ |P(bold(a), bold(b)) - P(bold(a), bold(c))| + |P(bold(d), bold(b)) + P(bold(d), bold(c))| <= 2 $
== From CHSH to Bell
- Here we do not assume the total spin is zero(This implies results are opposite if measured along the same direction: $P(bold(x), bold(x)) = -1$.). 

- Take the special Case $bold(d) = bold(c)$. Set the fourth direction $bold(d)$ to be the same as $bold(c)$. The inequality becomes:
  $ |P(bold(a), bold(b)) - P(bold(a), bold(c))| + |underbrace(P(bold(c), bold(c)), -1) + P(bold(c), bold(b))| <= 2 $
  Note that $P(bold(d), bold(c))$ becomes $P(bold(c), bold(c)) = -1$.
- Simplify Absolute Value. The term $|-1 + P(bold(c), bold(b))|$ is always non-positive (since $P in [-1, 1]$), so:
  $ |-1 + P(bold(c), bold(b))| = 1 - P(bold(c), bold(b)) $

Substitute and Rearrange:
  $ |P(bold(a), bold(b)) - P(bold(a), bold(c))| + 1 - P(bold(c), bold(b)) <= 2 $
  Subtracting 1 from both sides and moving $P(bold(c), bold(b))$:
  $ |P(bold(a), bold(b)) - P(bold(a), bold(c))| <= 1 + P(bold(b), bold(c)) $
  This recovers the *original Bell inequality* (using $P(bold(c), bold(b)) = P(bold(b), bold(c))$).
  
-  *Remark*: The original Bell inequality is a special case of CHSH inequality

== Maximal Violation

#grid(columns: 2, gutter: 20pt,
  [
    Take four coplanar vectors such that $angle(a, b)=angle(b, a')=angle(a', b')=pi/4$, and thus $angle(a, b')=(3 pi)/4$. Substituting these into the CHSH inequality:
    $ P(a, b)=P(b, a')=P(a', b)=P(a', b')=-1/sqrt(2) \ P(a, b')=1/sqrt(2) $
    The CHSH inequality becomes:
    $|P(bold(a), bold(b)) - P(bold(a), bold(b'))| + |P(bold(a'), bold(b)) + P(bold(a'), bold(b'))| =|-1/sqrt(2) - 1/sqrt(2)| + |-1/sqrt(2) - 1/sqrt(2)| = 2sqrt(2) approx 2.82 > 2 $ (Violation)

  ],
  align(center + horizon, image("images/Course/Violation.png", width: 70%))
)

== Experiment
#align(center, image("images/Course/Experiment.png", width: 60%))

CHSH inequality is favored by experimentalists.
- Robustness to Noise, not need for perfect alignment.
In 1969, John Clauser, Michael Horne, Abner Shimony, and Richard Holt did the real experiments @clauser1969proposed. The CHSH inequality involves four measurements. Alice chooses between two settings, $a$ and $a'$, and Bob chooses between two settings, $b$ and $b'$.

== Experiment

#align(center, image("images/Course/Experiment3.png", width: 90%))

Experimental loophole-free violation of a Bell inequality using entangled electron spins separated by 1.3 km
== Experiment

#align(center, image("images/Course/Experiment2.png", width: 100%))

Experimental loophole-free violation of a Bell inequality using entangled electron spins separated by 1.3 km


= CHSH Game

== Game Setting

#align(center, image("images/Course/CHSHsetting.png", width: 60%))

- Game begins with referee selecting two bits $x$ and $y$ *independently* and *uniformly at random*.
- Then referee sends $x$ to Alice and $y$ to Bob. Before the game starts, Alice and Bob can agree on any strategy and share any resources 
- Alice sends back to the referee a bit $a$, and Bob sends back a bit $b$.
Since they are spatially separated, Alice's response bit $a$ cannot depend on Bob's input bit $y$, and similarly, Bob's response bit $b$ cannot depend on Alice's input bit $x$.

== Winning Condition
Alice and Bob win the game if and only if:
$ x dot y=a plus.circle_2 b$

#align(center, table(
  columns: (auto, auto, auto),
  inset: 10pt,
  align: center + horizon,
  stroke: (x, y) => if y == 0 { (bottom: 1.5pt + navy) } else { (bottom: 0.5pt + navy) },
  table.header(
    [*Inputs $(x,y)$*],
    [*Winning Condition $(x dot y)$*],
    [*Required Player Action*]
  ),
  [$(0, 0)$], [$0$], [Same Answer $(a = b)$],
  [$(0, 1)$], [$0$], [Same Answer $(a = b)$],
  [$(1, 0)$], [$0$], [Same Answer $(a = b)$],
  [$(1, 1)$], [$1$], [Different Answers $(a eq.not b)$],
))
- where $plus.circle_2$ denotes addition modulo 2 (XOR),  $dot$ denotes multiplication (AND). 




== Classical Strategy (Proof by Contradiction)
Let's assume Alice decides her output based on her input via a function $a(x)$, and Bob via $b(y)$. To win $100 \%$ of the time, they must satisfy four simultaneous equations:
$
a(0) plus.circle_2 b(0)=0, quad a(0) plus.circle_2 b(1)=0 \
a(1) plus.circle_2 b(0)=0, quad a(1) plus.circle_2 b(1)=1
$
If we sum these four equations modulo 2 (XOR addition):
- *Left Hand Side*: Every term appears twice. Since $k plus.circle_2 k=0$, total sum is *0*.
- *Right Hand Side*: $0 plus.circle_2 0 plus.circle_2 0 plus.circle_2 1=1$.
Then we get $0=1$,contradiction. No deterministic strategy can satisfy all four conditions. The best classical strategy satisfies 3 out of 4 conditions: $ P_("classical") <= 3/4=0.75 $





== Breaching the Wall: A Quantum Approach

#grid(
  columns: (1.5fr, 1fr),
  gutter: 20pt,
  [
    *The Question:* Can Alice and Bob do better than $75 %$ using a quantum strategy?

    *The Core Idea:* Yes. By preparing and sharing an entangled quantum state before the game begins, they can achieve a higher win probability.

    *The Setup:* Alice holds qubit A, Bob holds qubit $B$. Together, the pair $(A, B)$ is in the entangled Bell state:
    $ |Phi^+ angle.r = (|00 angle.r + |11 angle.r) / sqrt(2) $
  ],
  align(center + horizon, image("images/Course/QStrategyCHSH.png", width: 100%))
)

== Toolkit(I):Defining the Measurement Basis

#grid(
  columns: (1.5fr, 1fr),
  gutter: 20pt,
  [
    Define a qubit state vector $|psi_theta angle.r$ for any real angle $theta$:
    $ |psi_theta angle.r = cos(theta)|0 angle.r + sin(theta)|1 angle.r $

    *Key Examples*
    - $|psi_0 angle.r = |0 angle.r$
    - $|psi_(pi/2) angle.r = |1 angle.r$
    - $|psi_(pi/4) angle.r = |+ angle.r$
    - $|psi_(-pi/4) angle.r = |- angle.r$

    *Geometric Intuition*
    
    These vectors represent points on a circle in the real plane (a slice of the Bloch sphere). 
  ],
    align(center + horizon, image("images/Course/Basis.png", width: 100%))
)

== Toolkit(II): Defining the Operators
Define a *unitary* matrix $U_theta$ that rotates the basis:
$ U_theta = |0 angle.r angle.l psi_theta| + |1 angle.r angle.l psi_(theta+pi/2)| $

Thistransforms the basis ${|psi_theta angle.r, |psi_(theta+pi/2) angle.r}$ into the standard computational basis ${|0 angle.r, |1 angle.r}$.


In the standard basis, this is a rotation matrix:
$ U_theta = mat(cos(theta), sin(theta); -sin(theta), cos(theta)) $

The inner product: $angle.l psi_alpha | psi_beta angle.r = cos(alpha - beta)$

Also, for the entangled state $|Phi^+ angle.r$: $angle.l psi_alpha times.circle psi_beta | Phi^+ angle.r = (cos(alpha) cos(beta) + sin(alpha) sin(beta)) / sqrt(2) = cos(alpha - beta) / sqrt(2) $

== Quantum Strategy (Intuitive)

#align(center, table(
  columns: (1fr, 1.5fr, 1.5fr),
  align: (col, row) => if row == 0 { center + horizon } else { left + top },
  fill: (col, row) => if row == 0 { orange.lighten(20%) } else { none },
  stroke: black,
  inset: 10pt,
  
  [*Initial State*], [*Alice's Actions (based on x)*], [*Bob's Actions (based on y)*],

  [Alice and Bob share the entangled state $|Phi^+ angle.r$.],
  [
    - If $x=0$, she applies $U_0$.
    - If $x=1$, she applies $U_(pi/4)$.
    - She then measures her qubit in the standard basis to get her answer $a$.
  ],
  [
    - If $y=0$, he applies $U_(pi/8)$.
    - If $y=1$, he applies $U_(-pi/8)$.
    - He then measures his qubit in the standard basis to get his answer $b$.
  ]
))

*Key Idea:* The choice of operations depends only on the local question received. The entanglement of the initial state coordinates their results.

== Quantum Strategy as a Quantum Circuit

#align(center, image("images/Course/Circuit.png", width: 100%))

== Case 1 (x, y) = (0, 0)

*Setup*
Alice applies $U_0$. Bob applies $U_(pi/8)$.

*State Evolution*

$ (U_0 times.circle U_(pi / 8)) | Phi^+ angle.r
  &= |00 angle.r angle.l psi_0 times.circle psi_(pi / 8) | Phi^+ angle.r + |01 angle.r angle.l psi_0 times.circle psi_(5 pi / 8) | Phi^+ angle.r \
  &+ |10 angle.r angle.l psi_(pi / 2) times.circle psi_(pi / 8) | Phi^+ angle.r + |11 angle.r angle.l psi_(pi / 2) times.circle psi_(5 pi / 8) | Phi^+ angle.r \
  &= (cos(-pi/8)|00 angle.r + cos(-(5 pi)/8)|01 angle.r + cos((3 pi)/8)|10 angle.r + cos(-pi/8)|11 angle.r) / sqrt(2) $

*Winning Probability*

$ Pr("win") = Pr(0,0) + Pr(1,1) = |cos(-pi/8)/sqrt(2)|^2 + |cos(-pi/8)/sqrt(2)|^2 = cos^2(pi/8) approx #text(fill: red, weight: "bold")[0.854] $

== Case 2, 3, 4 are the same Result

#grid(
  columns: (1fr, 1fr),
  gutter: 20pt,
  align(horizon)[
    The quantum strategy wins with the same probability in every single case:

    $ P_("win") = cos^2(pi/8) = (2+sqrt(2))/4 approx 0.854 $
    
 - This result is the maximum possible for any quantum strategy, a fact known as *Tsirelson's Bound*.
  ],
  align(center + horizon, image("images/Course/QuantumWinRate.png", width: 100%))
)



== Quantum Strategy Proof (Good Math)

*Here I also post a proof for you guys who are good at math.*
- We  employ the measurement postulate to determine the conditional probability distribution:

$ p_(A B | X Y)(a, b | x, y)= angle.l psi |_(A B) (Pi_(a | x) times.circle Pi_(b | y)) | psi angle.r_(A B) . $

- The winning probability with a particular quantum strategy is as follows:

  $ P=1/4 sum_(a, b, x, y in ZZ_2) delta_(x and y, a plus.circle_2 b) angle.l psi |_(A B) (Pi_(a | x) times.circle Pi_(b | y)) | psi angle.r_(A B) $

== Quantum Strategy Proof (Good Math)

Inputs $x$ and $y$ being equal to 00, 01, or 10, we know that  win if they send back the same results to the referee. The probability for this to happen with a given quantum strategy is:

$ angle.l psi |_(A B) (sum_(j in ZZ_2) Pi_(j | x) times.circle Pi_(j | y)) | psi angle.r_(A B) . $

The probability for this not to happen is:

$ angle.l psi |_(A B) (sum_(j in ZZ_2) Pi_(j | x) times.circle Pi_(j plus.circle_2 1 | y)) | psi angle.r_(A B) . $

== Quantum Strategy Proof (Good Math)
So, conditioned on $x$ and $y$ being equal to 00, 01, or 10, *the probability of winning minus the probability of losing* is:

$ angle.l psi |_(A B) (A_x times.circle B_y) | psi angle.r_(A B), $

where:

$ A_x := Pi_(0 | x) - Pi_(1 | x), quad B_y := Pi_(0 | y) - Pi_(1 | y) . $


== Derivation Tsirelson Bound
If $x$ and $y$ are both equal to one, then Alice and Bob should report back different results to win, and similar to the above, one can work out that the probability of winning minus the probability of losing is equal to
$ - angle.l psi |_(A B) (A_1 times.circle B_1) | psi angle.r_(A B) $
Thus, when averaging over all values of the input bits, the probability of winning minus the probability of losing is equal to:
$ 1/4 angle.l psi |_(A B) C_(A B) | psi angle.r_(A B) $

$C_(A B)$ is the CHSH operator, defined as:

$ C_(A B) := A_0 times.circle B_0 + A_0 times.circle B_1 + A_1 times.circle B_0 - A_1 times.circle B_1 $
We can check that : $C_(A B)^2 = 4 - [A_0, A_1] times.circle [B_0, B_1] $.

Consider the following setting: Alice and Bob share the Bell state $|beta_(00)angle.r$, and:
- If Alice receives $x=0$ , then she performs a measurement of Pauli $Z$ on her system, i.e., $A_0=Z$.
- If Alice receives $x=1$ , performs $A_1=X$.
- If Bob receives $y=0$ , performs Pauli-like $Z'$ on his system, i.e., $B_0=Z':=(Z+X) / sqrt(2)$.
- If Bob receives $y=1$ , performs Pauli-like $X'$ on his system, i.e., $B_1=X':=(Z-X) / sqrt(2)$.
- Reflection: Show that the Pauli-like operators $B_0$ and $B_1$ defined above have eigenvalues $plus.minus 1$.

== Norm

Recall that the spectral norm $norm(Q)_2$ of a linear operator $Q$ is equal to its largest singular value. It obeys the following relations:

  1. Absolute homogeneity: $norm(alpha Q)_2=|alpha| norm(Q)_2$ for all scalar $alpha$.

  2. Sub-additivity: $norm(Q+R)_2 <= norm(Q)_2+norm(R)_2$, where $R$ is another linear operator.

  3. Sub-multiplicativity: $norm(Q R)_2 <= norm(Q)_2 norm(R)_2$.

  4. $norm(Q times.circle R)_2=norm(Q)_2 norm(R)_2$.

== Norm

Using these properties, we find that:
  $ norm(C_(A B)^2)_2 &= norm(4 - [A_0, A_1] times.circle [B_0, B_1])_2 \
  &<= norm(4)_2 + norm([A_0, A_1] times.circle [B_0, B_1])_2 \
  &= 4 + norm([A_0, A_1])_2 norm([B_0, B_1])_2 $

 Note that:
  $ norm([A_0, A_1])_2 &= norm(Z X-X Z)_2 \
  &= 2 norm(Z X)_2 = 2 sqrt(lambda_max (X^dagger Z^dagger Z X)) \
  &= 2 sqrt(lambda_max (1)) = 2 $

  $ norm([B_0, B_1])_2 &= norm(Z' X' - X' Z')_2 \
  &= 2 norm(X Z)_2 = 2 sqrt(lambda_max (Z^dagger X^dagger X Z)) \
  &= 2 sqrt(lambda_max (1)) = 2 $

Thus, we have $norm(C_(A B)^2)_2 <= 4+2 dot 2=8$, which implies that:
  $ norm(C_(A B))_2 <= sqrt(8) = 2 sqrt(2) $

Given this bound and the expression for winning probability difference, the probability of winning minus the probability of losing can never be larger than $sqrt(2) / 2$ for any quantum strategy. 

Combined with the fact that the probability of winning summed with the probability of losing is equal to one, we find that the winning probability of any quantum strategy can never be larger than:

$ 1/2 + 1/(2 sqrt(2)) = cos^2(pi/8) approx 85.4% $

#grid(
  columns: (1fr, 1fr),
  gutter: 20pt,
  image("images/Course/ClassicalWin.png", width: 70%),
  image("images/Course/QuantumWin.png", width:70%),
)

= GHZ game

== GHZ Game

#grid(
  columns: (1.5fr, 1fr),
  gutter: 20pt,
  [
    - *Players:* Alice, Bob, and Charlie.
    
    - *Setup* ：The Referee gives each player a bit $x, y, z$. Each player returns a bit, $a, b, c$
    
    - *Promise:* The inputs are not fully random. They are chosen from the set ${(0,0,0),(0,1,1),(1,0,1),(1,1,0)}$. This means the inputs always satisfy $x plus.circle y plus.circle z = 0$. This promise is known to all players.
        
    - *Winning Condition:* The players' outputs must satisfy:
      $ a plus.circle b plus.circle c = x or y or z $
  ],
  align(center + horizon, image("images/Course/GHZgame.png", width: 120%))
)

== Classical Situation
If classical strategy exists that wins $100 %$. This means each player has a predetermined answer for each possible input: $a(x), b(y), c(z)$.

We can write down the winning conditions for the four possible inputs:

#grid(
  columns: (1fr, 1fr),
  gutter: 10pt,
  [1. $a(0) plus.circle b(0) plus.circle c(0) = 0$], [2. $a(0) plus.circle b(1) plus.circle c(1) = 1$],
  [3. $a(1) plus.circle b(0) plus.circle c(1) = 1$], [4. $a(1) plus.circle b(1) plus.circle c(0) = 1$]
)

Now, let's sum all four equations (modulo 2):

$ (a(0) plus.circle a(0)) plus.circle (a(1) plus.circle a(1)) plus.circle (b(0) plus.circle b(0)) \
  plus.circle (b(1) plus.circle b(1)) plus.circle (c(0) plus.circle c(0)) plus.circle (c(1) plus.circle c(1)) = 0 plus.circle 1 plus.circle 1 plus.circle 1 $

As $k plus.circle k = 0$, the entire left side sums to 0. The right side sums to 1.

$ #text(weight: "bold", size: 20pt)[0 = 1] $

*Conclusion:* No classical strategy can win all four rounds. The best classical strategy wins with probability $3/4 = 75 %$.

== Quantum Stragety for GHZ

#align(center, image("images/Course/GHZQstrategy.png", width: 90%))

== 100% Winning Probability for Quantum Strategy

#align(center, image("images/Course/GHZ2.png", width: 90%))

== Nowadays

#align(center, image("images/PRL.png", width: 80%))

There many quantum game cooked even recently(2025), and many of them show the power of quantum (100% winning rate while it is impossible for classical situation).


= Outlook

== What was once a paradox is now a resource.
 
- The confirmation of entanglement's non-local power was not an endpoint. It became the cornerstone of the * second quantum revolution. *
#pause



#grid(
  columns: (1fr, 1fr, 1fr),
  gutter: 5pt,
  align: center + top,
  
  image("images/Course/QC.png", height: 90pt),
  image("images/Course/Crypto.png", height: 90pt),
  image("images/Course/Teleportation.png", height: 90pt),

  [
    *Quantum Computing* \
    Entanglement creates the parallel processing power for quantum algorithms to solve problems intractable for classical computers.@deutsch1992rapid
  ],
  [
    *Quantum Cryptography* \
    The CHSH game itself forms the basis of device-independent security protocols. @lo2012measurement
  ],
  [
    *Quantum Teleportation* \
    Entanglement is the key resource to transfer quantum information from one location to another.@bennett1993teleporting
  ]
)





== Extra Information: Jozsa's Talk

#grid(columns: (1fr, 2fr), gutter: 20pt,
  image("images/Course/jozsa.jpg", width: 100%),
  align(horizon)[
    *Topic:* A Century of Quantum Physics: Quantum Computing, Teleportation and Other Surprises

    *Presenter:* Prof. Richard Jozsa (University of Cambridge)

    *Time:* Today! 24 November 2025 (Mon.), 3:30pm -- 4:30pm

    *Venue:* Stage Area, 521S, W1, Maker Space, HKUST(GZ)

    It is our great honor to meet Prof. Jozsa today. Who is the founder of Deutsch-Jozsa algorithm and Quantum teleportation. Don't miss this opportunity!
  ]
)
#bibliography("refs.bib")
