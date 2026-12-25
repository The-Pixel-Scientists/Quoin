#import "template/lib.typ": *
#set text(lang: "en", region: "gb")
#show: cv

#slot("title")



#slot("role")



#slot("contact")



#slot("body")

#prompt[Two or three lines on what you do and what you are looking for.]

= Experience

#prompt(level: 2)[Job title, employer]

#prompt[When you started and finished, and where.]

#prompt[What you did there and what came of it. A short list reads well.]

= Education

#prompt(level: 2)[Course, place]

#prompt[When you finished, and the result.]

= Skills

#prompt[The things the job asks for that you can do.]
