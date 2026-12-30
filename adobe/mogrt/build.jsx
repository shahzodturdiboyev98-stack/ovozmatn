// OvozMatn Karaoke.mogrt shablonini yasaydi. After Effects: File > Scripts > Run Script File.
// Premiere slayderlarni doim 0–100 oralig'ida ushlaydi, shuning uchun hamma qiymat shu oraliqqa keltirilgan:
//   O'lcham: 1 = 4 px;  Joylashuv Y: 50 = markaz, 0/100 = ±1080 px;  So'z kattalashishi: +%;  O'tish: 1/100 soniya.
// Shu fayl ikki marta ishga tushadi: birinchisi yasaydi (keyin Essential Graphics'da Matn > Edit Properties >
// Enable Custom Font Selection belgilanadi), ikkinchisi eksport qiladi.
// Avval loyihani shu papkadagi vaqtinchalik .aep ga saqlaydi, ochiq turgan loyiha fayliga yozmaydi.
(function () {
  var dir = new File($.fileName).parent, log = [], NAME = "OvozMatn Karaoke";
  function out() { var f = new File(dir.fsName + "/karaoke_natija.txt"); f.encoding = "UTF-8"; f.open("w"); f.write(log.join("\n")); f.close(); }
  try {
    for (var x = 1; x <= app.project.numItems; x++) {
      if (app.project.item(x).name === NAME && app.project.file && /^karaoke_shablon_2/.test(app.project.file.name)) {
        app.project.save();
        log.push("eksport: " + app.project.item(x).exportAsMotionGraphicsTemplate(true, dir.fsName)); out(); return;
      }
    }
    app.project.save(new File(dir.fsName + "/karaoke_shablon_2.aep"));
    for (x = app.project.numItems; x >= 1; x--) if (app.project.item(x).name === NAME) app.project.item(x).remove();
    var c = app.project.items.addComp(NAME, 2160, 2160, 1, 12, 30);
    var tm = c.layers.addText("0,0.5,1"), l = c.layers.addText("Karaoke matni shu"), i, p, d;
    tm.name = "Vaqtlar"; tm.enabled = false;
    l.name = "Matn";
    var T = l.property("ADBE Text Properties"), D = T.property("ADBE Text Document");
    d = D.value; d.resetCharStyle(); d.resetParagraphStyle();
    d.font = "Arial-BoldMT"; d.fontSize = 100; d.applyFill = true; d.fillColor = [1, 1, 1];
    d.applyStroke = true; d.strokeColor = [0, 0, 0]; d.strokeWidth = 10; d.strokeOverFill = false;
    d.justification = ParagraphJustification.CENTER_JUSTIFY;
    D.setValue(d);
    function ctl(kind, name, val) { var e = l.property("ADBE Effect Parade").addProperty(kind); e.name = name; l.property("ADBE Effect Parade").property(name).property(1).setValue(val); }
    ctl("ADBE Slider Control", "O'lcham", 25);
    ctl("ADBE Slider Control", "Joylashuv Y", 50);
    ctl("ADBE Color Control", "Matn rangi", [1, 1, 1, 1]);
    ctl("ADBE Slider Control", "Rejim", 1);
    ctl("ADBE Slider Control", "Xiralik", 35);
    ctl("ADBE Color Control", "So'z rangi", [1, 0.83, 0, 1]);
    ctl("ADBE Slider Control", "So'z kattalashishi", 0);
    ctl("ADBE Slider Control", "O'tish", 15);
    var tr = l.property("ADBE Transform Group");
    tr.property("ADBE Scale").expression = "var s = effect(\"O'lcham\")(1) * 4; [s, s]";
    tr.property("ADBE Position").expression = "[thisComp.width / 2, thisComp.height / 2 + (effect(\"Joylashuv Y\")(1) - 50) * 21.6]";
    function anim(name, props, amount) {
      var A = T.property("ADBE Text Animators"), k, q;
      A.addProperty("ADBE Text Animator").name = name;
      var g = function () { return T.property("ADBE Text Animators").property(name); };
      g().property("ADBE Text Selectors").addProperty("ADBE Text Expressible Selector");
      g().property("ADBE Text Selectors").property(1).property("ADBE Text Range Type2").setValue(3);
      for (k = 0; k < props.length; k++) {
        g().property("ADBE Text Animator Properties").addProperty(props[k][0]);
        q = g().property("ADBE Text Animator Properties").property(props[k][0]);
        q.expression = props[k][1];
        if (q.expressionError) log.push("XATO " + name + "/" + props[k][0] + ": " + q.expressionError);
      }
      q = g().property("ADBE Text Selectors").property(1).property("ADBE Text Expressible Amount");
      q.expression = amount;
      if (q.expressionError) log.push("XATO " + name + "/amount: " + q.expressionError);
    }
    var H = "var S = thisComp.layer(\"Vaqtlar\").text.sourceText.value.toString().split(\",\"), t = time + 0.001, f = Math.max(0.001, effect(\"O'tish\")(1) / 100), m = Math.round(effect(\"Rejim\")(1));\n" +
      "var i = Math.min(textIndex, S.length) - 1, a = parseFloat(S[i]);\n";
    anim("Asosiy rang", [["ADBE Text Fill Color", "effect(\"Matn rangi\")(1)"]], "[100, 100, 100]");
    anim("Yonib borish", [["ADBE Text Opacity", "effect(\"Xiralik\")(1)"]], H + "var v = m == 2 ? 0 : linear(t, a, a + f, 100, 0);\n[v, v, v]");
    anim("Faol so'z", [["ADBE Text Fill Color", "effect(\"So'z rangi\")(1)"], ["ADBE Text Scale 3D", "var s = 100 + effect(\"So'z kattalashishi\")(1); [s, s, 100]"]],
      H + "var b = i + 1 < S.length ? parseFloat(S[i + 1]) : 1e6;\nvar v = m == 1 ? 0 : Math.min(linear(t, a, a + f, 0, 100), linear(t, b, b + f, 100, 0));\n[v, v, v]");
    var M = T.property("ADBE Text More Options");
    M.property("ADBE Text Anchor Point Option").setValue(2); M.property("ADBE Text Anchor Point Align").setValue([0, -35]);

    c.motionGraphicsTemplateName = NAME;
    c.openInEssentialGraphics();
    function add(prop, n) { if (!prop.canAddToMotionGraphicsTemplate(c)) { log.push("qo'shib bo'lmaydi: " + n); return; } log.push(n + ": " + prop.addToMotionGraphicsTemplateAs(c, n)); }
    add(D, "Matn");
    add(tm.property("ADBE Text Properties").property("ADBE Text Document"), "Vaqtlar");
    var names = ["O'lcham", "Joylashuv Y", "Matn rangi", "Rejim", "Xiralik", "So'z rangi", "So'z kattalashishi", "O'tish"];
    for (i = 0; i < names.length; i++) add(l.property("ADBE Effect Parade").property(names[i]).property(1), names[i]);
    app.project.save();
    log.push("AE " + app.version);
  } catch (e) { log.push("XATO " + e.toString() + " @" + e.line); }
  out();
})();
