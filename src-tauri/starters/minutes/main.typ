#import "template/lib.typ": *
#set text(lang: "en", region: "gb")
#show: minutes

#slot("title")



#slot("details")



#slot("present")



#slot("body")

#prompt(level: 1)[First item]

#prompt[What was said, in a sentence or two, and what was agreed.]

#prompt(level: 1)[Second item]

#prompt[Say who agreed to do what. It goes in the actions below as well.]

#slot("actions")



#slot("next")
