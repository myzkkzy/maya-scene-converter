//Maya ASCII 2026 scene
//Name: face_with_hole.ma
//Codeset: 65001
// Hand-written fixture for msc tests (docs/testing.md).
// The default "top" camera is placed as Maya saves it with Y up (ADR 0017).
// One 4x4 face on the XZ plane facing +Y with a 2x2 square hole in the middle:
// 8 vertices, 8 hard edges, 1 face with 1 hole (12 square units).
requires maya "2026";
currentUnit -l centimeter -a degree -t film;
fileInfo "application" "maya";
fileInfo "product" "Maya 2026";
fileInfo "version" "2026";
createNode transform -s -n "top";
	setAttr ".v" no;
	setAttr ".t" -type "double3" 0 1000.1 0 ;
	setAttr ".r" -type "double3" -90 0 0 ;
createNode camera -s -n "topShape" -p "top";
	setAttr ".o" yes;
createNode transform -n "pHoled";
createNode mesh -n "pHoledShape" -p "pHoled";
	setAttr -s 8 ".vt[0:7]"  -2 0 2 2 0 2 2 0 -2 -2 0 -2 -1 0 1 1 0 1 1 0 -1 -1 0 -1;
	setAttr -s 8 ".ed[0:7]"  0 1 0 1 2 0 2 3 0 3 0 0 4 5 0 5 6 0 6 7 0 7 4 0;
	setAttr ".fc[0]" -type "polyFaces" 
		f 4 0 1 2 3
		h 4 -8 -7 -6 -5;
select -ne :time1;
	setAttr ".o" 1;
	setAttr ".unw" 1;
// End of face_with_hole.ma
