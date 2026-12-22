//Maya ASCII 2026 scene
//Name: reference_scene.ma
//Codeset: 65001
// Hand-written fixture for msc tests (docs/testing.md).
// References reference_prop.ma twice (ADR 0024):
// - "a": moved by 2 0 0 with a reference edit
// - "b": put under the scene's group "set", its tile animated by the scene's
//   curve and assigned to the scene's blue lambert, through placeholders
file -rdi 1 -ns "a" -rfn "aRN" -op "v=0;" -typ "mayaAscii" "reference_prop.ma";
file -rdi 1 -ns "b" -rfn "bRN" -op "v=0;" -typ "mayaAscii" "reference_prop.ma{1}";
file -r -ns "a" -dr 1 -rfn "aRN" -op "v=0;" -typ "mayaAscii" "reference_prop.ma";
file -r -ns "b" -dr 1 -rfn "bRN" -op "v=0;" -typ "mayaAscii" "reference_prop.ma{1}";
requires maya "2026";
currentUnit -l centimeter -a degree -t film;
createNode transform -s -n "top";
	setAttr ".v" no;
	setAttr ".t" -type "double3" 0 1000.1 0 ;
	setAttr ".r" -type "double3" -90 0 0 ;
createNode camera -s -n "topShape" -p "top";
	setAttr ".o" yes;
createNode transform -n "set";
	setAttr ".t" -type "double3" 0 0 5 ;
createNode lambert -n "blueMat";
	setAttr ".dc" 1;
	setAttr ".c" -type "float3" 0 0 1 ;
createNode shadingEngine -n "blueSG";
	setAttr ".ihi" 0;
	setAttr ".ro" yes;
createNode animCurveTL -n "b:tile_translateY";
	setAttr ".tan" 2;
	setAttr -s 2 ".ktv[0:1]"  1 1 11 3;
createNode reference -n "aRN";
	setAttr ".ed" -type "dataReferenceEdits" 
		"aRN"
		"aRN" 0
		"aRN" 2
		2 "|a:prop" "translate" " -type \"double3\" 2 0 0"
		2 "|a:prop" "translateX" " -av";
createNode reference -n "bRN";
	setAttr -s 2 ".phl";
	setAttr ".phl[1]" 0;
	setAttr ".phl[2]" 0;
	setAttr ".ed" -type "dataReferenceEdits" 
		"bRN"
		"bRN" 0
		"bRN" 4
		0 "|b:prop" "|set" "-s -r "
		3 "|set|b:prop|b:tile|b:tileShape.instObjGroups" "b:propSG.dagSetMembers" 
		"-na"
		5 4 "bRN" "|set|b:prop|b:tile.translateY" "bRN.placeHolderList[1]" 
		""
		5 3 "bRN" "|set|b:prop|b:tile|b:tileShape.instObjGroups" "bRN.placeHolderList[2]" 
		"b:propSG.dsm";
select -ne :time1;
	setAttr ".o" 1;
connectAttr "b:tile_translateY.o" "bRN.phl[1]";
connectAttr "bRN.phl[2]" "blueSG.dsm" -na;
connectAttr "blueMat.oc" "blueSG.ss";
connectAttr "blueSG.pa" ":renderPartition.st" -na;
// End of reference_scene.ma
