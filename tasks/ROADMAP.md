# Big picture
This app should be able to:
- display any confirming PDF
- have a UI similar to evince
- narrow view one the left shows page previews by default
- main view in the middle shows PDF pages
- left and main view scrolls simulataniously
- it is possible to search text within PDF
- it is possible to iterate throw search results
- search results are highlighted with yellow (only in the main view)
- when user closes the search, all highlights disappear
- if user jumps to the search result, both views are scrolled to the page containing result
- left view can be switched to bookmarks mode
- in bookmarks mode left menu no longer shows page previews, but instead shows a list of bookmarks sorted by page of the bookmark
- if user clicks a bookmark list entry, main view moves to the bookmark page
- if user switches left view to page preview mode, the current page (the one in the main view) should be in the middle of left view
- there is an option in the top menu to open a new file
- there is an option in the top menu for recent files, with top 5 recents
- recent files list is stored in $HOME/.config/provoli/recents.yaml, only 5 last elements are stored
- UI should be covered by iced tests

