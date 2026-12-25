#import "template/lib.typ": *
#set text(lang: "en", region: "gb")
#show: newsletter

#slot("title")



#slot("issue")



#slot("picture")



#slot("lead")



#slot("body")

#prompt(level: 1)[First story]

#prompt[Who, what, when and why it matters to the reader.]

#prompt(level: 1)[Second story]

#prompt[Two or three short paragraphs are plenty.]

#prompt(level: 1)[Third story]

#prompt[End with what the reader can do next.]

#slot("dates")



#slot("contact")
