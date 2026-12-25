"""The Java editor called crests and sigils after the character ("Auron Crest"). The game calls them after the
sun, the moon and the planets ("Mars Crest"), so they get that name, with the character in brackets."""
SIGNS = {
    'Tidus': 'Sun', 'Yuna': 'Moon', 'Auron': 'Mars', 'Kimahri': 'Saturn', 'Wakka': 'Jupiter', 'Lulu': 'Venus', 'Rikku': 'Mercury',
}
# Java name -> game name
NAMES = {f'{who} {kind}': f'{sign} {kind} ({who})' for who, sign in SIGNS.items() for kind in ('Crest', 'Sigil')}
