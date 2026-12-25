#import "template/lib.typ": *
#set text(lang: "en", region: "gb")
#show: briefing

#slot("title")



#slot("details")



#slot("points")



#slot("ask")



#slot("body")

= Background

#prompt[What has happened so far, in a paragraph or two.]

= Options

#prompt[The choices, with what each would cost and change.]

= Next steps

#prompt[What happens after the decision, and who does it.]

#slot("contact")
