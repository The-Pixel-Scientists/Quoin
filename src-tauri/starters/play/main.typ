#import "template/lib.typ": *
#set text(lang: "en", region: "gb")
#show: play

#slot("title")



#slot("author")



#slot("contact")



#slot("people")

#prompt(level: 1)[Characters]

#prompt[Each of them, with a few words on who they are.]

#slot("body")

#prompt(level: 1)[Act One]

#prompt(style: direction)[Where it is, and what we see when the lights go up.]

#prompt(style: character)[Name]

#prompt(style: speech)[What they say. Return goes on to the next name.]
