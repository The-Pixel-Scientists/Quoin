#import "template/lib.typ": *
#set text(lang: "en", region: "gb")
#show: thesis

#slot("title")



#slot("author")



#slot("degree")



#slot("date")



#slot("abstract")



#slot("acknowledgements")



#slot("body")

= Introduction

#prompt[The question, why it matters and how the thesis answers it.]

= Literature review

#prompt[What is already known, and what is missing.]

= Methods

#prompt[What you did, in enough detail that someone else could do it again.]

= Results

#prompt[What you found.]

= Discussion

#prompt[What the results mean and where they fall short.]

= Conclusion

#prompt[What the thesis adds, and what should come next.]
