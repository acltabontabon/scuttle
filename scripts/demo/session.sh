# The session record.sh films. Sourced, not run on its own: `ui` and `beat`
# come from there.
#
# The story, in order: rummage, see what turned up and what is recommended,
# clean that up after a look at every path, go and look at the Drawer, put one
# thing back. It deliberately ends with something coming back — "you can always
# undo this" is the most important thing about Scuttle, and a demo that ends with
# something deleted says the opposite.
#
# Pauses are generous enough to read and no longer. A demo that has to be
# paused to be followed is a demo nobody follows; one that idles is a demo
# nobody finishes.

beat 1.8                            # the home screen: a creature and a button

ui click "Rummage"
beat 6.0                            # the rummage itself: which area it is in,
                                    # the count climbing, the creature busy —
                                    # then it hands over to the findings on
                                    # its own, a moment after it finishes
beat 3.6                            # grouped by project, with a reason each

ui click "Clean up what"            # everything it recommends, in one go
beat 3.4                            # the review: every path, and what it costs

ui click "Move "                    # nothing is deleted; it is out of the way
beat 3.0

ui click "Open the Drawer"          # where it went, and where it came from
beat 2.8

ui click "Put it back"              # and back to exactly where it was
beat 2.2
