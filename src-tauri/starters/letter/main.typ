#import "template/lib.typ": *
#set text(lang: "en", region: "gb")
#show: letter

#slot("sender")



#slot("recipient")



#slot("date")



#slot("subject")



#slot("body")

#prompt[Dear name,]

#prompt[Say why you are writing in the first paragraph.]

#prompt[Give the detail in the paragraphs after it.]

#slot("sign-off")

Yours sincerely,

#prompt[Your name]
