//Maya ASCII 2026 scene
//Name: plane.ma
//Codeset: 65001
// Hand-written fixture for msc tests (docs/testing.md).
// The default "top" camera is placed as Maya saves it with Y up (ADR 0017).
// A 2x2 plane on the XZ plane facing +Y, 2 units wide, without construction history:
// 9 vertices, 12 soft edges, 4 quads, 9 UVs in "map1".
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
createNode transform -n "pPlane1";
createNode mesh -n "pPlaneShape1" -p "pPlane1";
	setAttr -k off ".v";
	setAttr ".uvst[0].uvsn" -type "string" "map1";
	setAttr -s 9 ".uvst[0].uvsp[0:8]" -type "float2" 0 0 0.5 0 1 0 0 0.5 0.5 0.5
		 1 0.5 0 1 0.5 1 1 1;
	setAttr ".cuvs" -type "string" "map1";
	setAttr -s 9 ".vt[0:8]"  -1 0 1 0 0 1 1 0 1 -1 0 0 0 0 0 1 0 0 -1 0 -1 0 0 -1
		 1 0 -1;
	setAttr -s 12 ".ed[0:11]"  0 1 1 1 2 1 3 4 1 4 5 1 6 7 1 7 8 1 0 3 1 1 4 1
		 2 5 1 3 6 1 4 7 1 5 8 1;
	setAttr -s 4 -ch 16 ".fc[0:3]" -type "polyFaces" 
		f 4 0 7 -3 -7
		mu 0 4 0 1 4 3
		f 4 1 8 -4 -8
		mu 0 4 1 2 5 4
		f 4 2 10 -5 -10
		mu 0 4 3 4 7 6
		f 4 3 11 -6 -11
		mu 0 4 4 5 8 7;
select -ne :time1;
	setAttr ".o" 1;
	setAttr ".unw" 1;
select -ne :initialShadingGroup;
	setAttr -s 1 ".dsm";
	setAttr ".ro" yes;
connectAttr "pPlaneShape1.iog" ":initialShadingGroup.dsm" -na;
// End of plane.ma
